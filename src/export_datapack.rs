use crate::mc_version::McVersion;
use crate::world::{TxRecord, World, sec_idx};
use serde::Serialize;
use serde_json::json;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{Cursor, Write};
use std::path::Path;
use std::time::{Instant, SystemTime, UNIX_EPOCH};
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

#[derive(Debug, Clone, Serialize)]
pub struct DatapackExportResult {
    pub path: String,
    pub filename: String,
    pub mc_version: String,
    pub pack_format: i32,
    pub function_dir: String,
    pub total_blocks: usize,
    pub total_commands: usize,
    pub total_batches: usize,
    pub blocks_per_tick: usize,
    pub estimated_duration_sec: f32,
    pub order_used: String,
    pub file_size_bytes: u64,
    pub elapsed_ms: u64,
    pub commands_guide: Vec<String>,
}

fn sanitize_stem(raw: &str) -> String {
    crate::io_guard::sanitize_safe_stem(raw, "Ouranix_Build")
}

/// Adapt a block spec (`minecraft:poplar_planks[axis=y]` etc.) for target `McVersion`
/// so exporting to older servers (e.g. 1.20.1) never emits invalid command block IDs!
fn adapt_block_cmd(full_spec: &str, ver: McVersion) -> String {
    let (base_part, raw_props_part) = match full_spec.find('[') {
        Some(idx) => (&full_spec[..idx], Some(&full_spec[idx..])),
        None => (full_spec, None),
    };
    // Strip Ouranix-internal visual properties (e.g. `ouranix_head=...`) so commands are 100% pure vanilla!
    let clean_props: Option<String> = raw_props_part.and_then(|p| {
        if !p.contains("ouranix_head=") {
            return Some(p.to_string());
        }
        let inner = p.trim_start_matches('[').trim_end_matches(']');
        let kept: Vec<&str> = inner
            .split(',')
            .map(|kv| kv.trim())
            .filter(|kv| !kv.is_empty() && !kv.starts_with("ouranix_head="))
            .collect();
        if kept.is_empty() {
            None
        } else {
            Some(format!("[{}]", kept.join(",")))
        }
    });
    let props_part = clean_props.as_deref();
    let (ns, raw) = base_part
        .split_once(':')
        .unwrap_or(("minecraft", base_part));
    let raw_cmd = if ns != "minecraft" {
        match props_part {
            Some(p) => format!("{}:{}{}", ns, raw, p),
            None => format!("{}:{}", ns, raw),
        }
    } else if let Some(sub) = ver.substitute_vanilla_block(raw) {
        // Keep properties only if they're generic directional/slab/stair states likely compatible with replacement;
        // if block class changed completely, omit properties cleanly so Minecraft command parser never rejects it!
        let same_family = (raw.ends_with("_stairs") && sub.ends_with("_stairs"))
            || (raw.ends_with("_slab") && sub.ends_with("_slab"))
            || (raw.ends_with("_wall") && sub.ends_with("_wall"))
            || (raw.ends_with("_fence") && sub.ends_with("_fence"))
            || (raw.ends_with("_door") && sub.ends_with("_door"))
            || (raw.ends_with("_trapdoor") && sub.ends_with("_trapdoor"))
            || (raw.ends_with("_log") && sub.ends_with("_log"));
        if same_family {
            if let Some(p) = props_part {
                format!("minecraft:{}{}", sub, p)
            } else {
                format!("minecraft:{}", sub)
            }
        } else {
            format!("minecraft:{}", sub)
        }
    } else {
        match props_part {
            Some(p) => format!("minecraft:{}{}", raw, p),
            None => format!("minecraft:{}", raw),
        }
    };
    crate::io_guard::sanitize_mc_block_spec(&raw_cmd)
}

type DatapackVoxelPlan = (Vec<(i32, i32, i32, u16)>, String, [i32; 3]);

/// Collect ordered block placement stream `(x, y, z, block_id)` using TxRecord history OR architectural Y-rise/radial growth.
fn collect_ordered_placements(
    world: &World,
    bounds: Option<[i32; 6]>,
    requested_order: &str,
) -> Result<DatapackVoxelPlan, String> {
    let info = world.info();
    let wb = info
        .bounds
        .ok_or_else(|| "当前世界为空，无法导出游戏内自动生长数据包！".to_string())?;
    let (min_x, min_y, min_z, max_x, max_y, max_z) = if let Some(b) = bounds {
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
    let origin = [(min_x + max_x) / 2, min_y, (min_z + max_z) / 2];
    let cx = (min_x + max_x) as f32 * 0.5;
    let cz = (min_z + max_z) as f32 * 0.5;

    let in_bounds = |x: i32, y: i32, z: i32| -> bool {
        x >= min_x && x <= max_x && y >= min_y && y <= max_y && z >= min_z && z <= max_z
    };

    let want = requested_order.trim().to_lowercase();
    let use_history = match want.as_str() {
        "history" => !world.undo_stack.is_empty(),
        "layer_rise" | "radial_bloom" => false,
        _ => world.undo_stack.len() >= 2,
    };

    if use_history {
        // Replay exact transaction history on a scratch clone to capture genuine step-by-step growth!
        let mut scratch = world.clone_for_studio(true);
        while scratch.undo().is_some() {}

        let mut ordered: Vec<(i32, i32, i32, u16)> = Vec::new();
        // Also emit any pre-existing non-air base blocks first (sorted bottom-up)
        let mut base_blocks: Vec<(i32, i32, i32, u16)> = Vec::new();
        for (&(ccx, ccz), col) in &scratch.chunks {
            if col.non_air == 0 {
                continue;
            }
            let bx0 = ccx * 16;
            let bz0 = ccz * 16;
            for (&sy, sec) in &col.sections {
                if sec.non_air == 0 {
                    continue;
                }
                let by0 = sy * 16;
                for ly in 0..16 {
                    for lz in 0..16 {
                        for lx in 0..16 {
                            let id = sec.blocks[sec_idx(lx, ly, lz)];
                            if id != 0 {
                                let (wx, wy, wz) =
                                    (bx0 + lx as i32, by0 + ly as i32, bz0 + lz as i32);
                                if in_bounds(wx, wy, wz) {
                                    base_blocks.push((wx, wy, wz, id));
                                }
                            }
                        }
                    }
                }
            }
        }
        base_blocks.sort_by_key(|&(x, y, z, _)| (y, z, x));
        ordered.extend(base_blocks);

        while !scratch.redo_stack.is_empty() {
            let is_deltas = matches!(
                scratch.redo_stack.last(),
                Some(TxRecord::BlockDeltas { .. })
            );
            let mut step_changes: Vec<(i32, i32, i32, u16)> = Vec::new();
            if is_deltas {
                if let Some(TxRecord::BlockDeltas { deltas, .. }) = scratch.redo_stack.last() {
                    let mut final_map: HashMap<(i32, i32, i32), u16> =
                        HashMap::with_capacity(deltas.len());
                    for &(x, y, z, _, new_v) in deltas {
                        if in_bounds(x, y, z) {
                            final_map.insert((x, y, z), new_v);
                        }
                    }
                    step_changes.extend(final_map.into_iter().map(|((x, y, z), v)| (x, y, z, v)));
                }
                let _ = scratch.redo();
            } else {
                let before = scratch.chunks.clone();
                let _ = scratch.redo();
                let mut keys: HashSet<(i32, i32)> = before.keys().copied().collect();
                keys.extend(scratch.chunks.keys().copied());
                for ck in keys {
                    let bc = before.get(&ck);
                    let ac = scratch.chunks.get(&ck);
                    let mut sys: HashSet<i32> = HashSet::new();
                    if let Some(c) = bc {
                        sys.extend(c.sections.keys().copied());
                    }
                    if let Some(c) = ac {
                        sys.extend(c.sections.keys().copied());
                    }
                    let bx0 = ck.0 * 16;
                    let bz0 = ck.1 * 16;
                    for sy in sys {
                        let bs = bc.and_then(|c| c.sections.get(&sy));
                        let as_ = ac.and_then(|c| c.sections.get(&sy));
                        let by0 = sy * 16;
                        for ly in 0..16 {
                            let wy = by0 + ly as i32;
                            for lz in 0..16 {
                                let wz = bz0 + lz as i32;
                                for lx in 0..16 {
                                    let wx = bx0 + lx as i32;
                                    if !in_bounds(wx, wy, wz) {
                                        continue;
                                    }
                                    let ov = bs.map_or(0, |s| s.get(lx, ly, lz));
                                    let nv = as_.map_or(0, |s| s.get(lx, ly, lz));
                                    if ov != nv {
                                        step_changes.push((wx, wy, wz, nv));
                                    }
                                }
                            }
                        }
                    }
                }
            }
            // Sort each step by (y, z, x) so RLE X-axis `/fill` merges runs cleanly!
            step_changes.sort_by_key(|&(x, y, z, _)| (y, z, x));
            ordered.extend(step_changes);
        }
        if !ordered.is_empty() {
            return Ok((ordered, "history".to_string(), origin));
        }
    }

    // Architectural Layer-Rise or Radial-Bloom ordering
    let mut blocks: Vec<(i32, i32, i32, u16)> = Vec::new();
    for (&(ccx, ccz), col) in &world.chunks {
        if col.non_air == 0 {
            continue;
        }
        let bx0 = ccx * 16;
        let bz0 = ccz * 16;
        if bx0 + 15 < min_x || bx0 > max_x || bz0 + 15 < min_z || bz0 > max_z {
            continue;
        }
        for (&sy, sec) in &col.sections {
            if sec.non_air == 0 {
                continue;
            }
            let by0 = sy * 16;
            if by0 + 15 < min_y || by0 > max_y {
                continue;
            }
            for ly in 0..16 {
                let wy = by0 + ly as i32;
                if wy < min_y || wy > max_y {
                    continue;
                }
                for lz in 0..16 {
                    let wz = bz0 + lz as i32;
                    if wz < min_z || wz > max_z {
                        continue;
                    }
                    for lx in 0..16 {
                        let wx = bx0 + lx as i32;
                        if wx < min_x || wx > max_x {
                            continue;
                        }
                        let id = sec.blocks[sec_idx(lx, ly, lz)];
                        if id != 0 {
                            blocks.push((wx, wy, wz, id));
                        }
                    }
                }
            }
        }
    }
    if blocks.is_empty() {
        return Err("选定区域内没有非空气方块，无法导出数据包！".to_string());
    }

    let order_used = if want == "radial_bloom" {
        blocks.sort_by_key(|&(x, y, z, _)| {
            let dx = x as f32 - cx;
            let dz = z as f32 - cz;
            let dist = (dx * dx + dz * dz).sqrt();
            let ring = ((dist * 1.25 + (y - min_y) as f32 * 0.90) * 4.0) as i64;
            (ring, y, z, x)
        });
        "radial_bloom"
    } else {
        // Sort (y, z, x) so bottom-to-top layer growth also maximizes X-axis `/fill` RLE compression!
        blocks.sort_by_key(|&(x, y, z, _)| (y, z, x));
        "layer_rise"
    };

    Ok((blocks, order_used.to_string(), origin))
}

/// Compress a slice of `(x, y, z, id)` into concise Minecraft `fill` / `setblock` commands relative to `origin`.
fn emit_rle_commands(
    chunk: &[(i32, i32, i32, u16)],
    origin: [i32; 3],
    id_to_cmd: &HashMap<u16, String>,
) -> Vec<String> {
    let mut cmds = Vec::with_capacity(chunk.len());
    let mut i = 0usize;
    while i < chunk.len() {
        let (x0, y0, z0, id) = chunk[i];
        let mut x1 = x0;
        let mut j = i + 1;
        // Merge up to 24 consecutive identical blocks along +X for fast, lag-free server execution!
        while j < chunk.len() && (x1 - x0) < 23 {
            let (nx, ny, nz, nid) = chunk[j];
            if nid == id && ny == y0 && nz == z0 && nx == x1 + 1 {
                x1 = nx;
                j += 1;
            } else {
                break;
            }
        }
        let blk = id_to_cmd
            .get(&id)
            .map(|s| s.as_str())
            .unwrap_or("minecraft:air");
        let dx0 = x0 - origin[0];
        let dy0 = y0 - origin[1];
        let dz0 = z0 - origin[2];
        if x1 > x0 {
            let dx1 = x1 - origin[0];
            cmds.push(format!(
                "fill ~{} ~{} ~{} ~{} ~{} ~{} {}",
                dx0, dy0, dz0, dx1, dy0, dz0, blk
            ));
        } else {
            cmds.push(format!("setblock ~{} ~{} ~{} {}", dx0, dy0, dz0, blk));
        }
        i = j;
    }
    cmds
}

/// Write an O(log N) binary-tree function dispatcher so even 2,000+ tick animations run with ZERO TPS lag!
fn write_dispatch_tree(
    zw: &mut ZipWriter<Cursor<Vec<u8>>>,
    opts: SimpleFileOptions,
    fn_dir: &str,
    lo: usize,
    hi: usize,
    is_root: bool,
) -> Result<(), String> {
    let fn_name = if is_root {
        "dispatch".to_string()
    } else {
        format!("d_{}_{}", lo, hi)
    };
    let mut body = String::new();
    let span = hi - lo + 1;
    if span <= 12 {
        for idx in lo..=hi {
            body.push_str(&format!(
                "execute if score #state ouranix_step matches {} run function ouranix:b_{:04}\n",
                idx, idx
            ));
        }
    } else {
        let mid = lo + (hi - lo) / 2;
        body.push_str(&format!(
            "execute if score #state ouranix_step matches {}..{} run function ouranix:d_{}_{}\n",
            lo, mid, lo, mid
        ));
        body.push_str(&format!(
            "execute if score #state ouranix_step matches {}..{} run function ouranix:d_{}_{}\n",
            mid + 1,
            hi,
            mid + 1,
            hi
        ));
        write_dispatch_tree(zw, opts, fn_dir, lo, mid, false)?;
        write_dispatch_tree(zw, opts, fn_dir, mid + 1, hi, false)?;
    }
    zw.start_file(format!("{}/{}.mcfunction", fn_dir, fn_name), opts)
        .map_err(|e| format!("写入调度函数失败: {}", e))?;
    zw.write_all(body.as_bytes())
        .map_err(|e| format!("写入调度内容失败: {}", e))?;
    Ok(())
}

/// Export a pure-vanilla Minecraft Java Auto-Build Animation Datapack (`.zip`),
/// compatible with MC `1.20.1` (`functions/`), `1.21.1`, `1.21.11`, and `26.3` (`function/`).
pub struct DatapackExportOpts<'a> {
    pub mc_version: McVersion,
    pub blocks_per_tick: usize,
    pub order: &'a str,
    pub sound_fx: bool,
    pub bounds: Option<[i32; 6]>,
}

pub fn export_build_datapack(
    world: &World,
    exports_dir: &Path,
    name: &str,
    opts: &DatapackExportOpts<'_>,
) -> Result<DatapackExportResult, String> {
    let DatapackExportOpts {
        mc_version,
        blocks_per_tick,
        order,
        sound_fx,
        bounds,
    } = *opts;
    let t0 = Instant::now();
    fs::create_dir_all(exports_dir).map_err(|e| format!("创建导出目录失败: {}", e))?;

    let bpt = blocks_per_tick.clamp(8, 2048);
    let (placements, order_used, origin) = collect_ordered_placements(world, bounds, order)?;
    let total_blocks = placements.len();

    // Pre-adapt every referenced block ID once for target MC version!
    let mut id_to_cmd: HashMap<u16, String> = HashMap::new();
    id_to_cmd.insert(0, "minecraft:air".to_string());
    for &(_, _, _, id) in &placements {
        id_to_cmd.entry(id).or_insert_with(|| {
            let vis = world.palette.vis(id);
            adapt_block_cmd(&vis.full_spec, mc_version)
        });
    }

    // MC 1.20.1 uses plural `functions/`, whereas 1.21.1 / 1.21.11 / 26.3 use singular `function/`!
    let pf = mc_version.pack_format();
    let is_plural = pf < 48;
    let fn_dir = if is_plural {
        "data/ouranix/functions"
    } else {
        "data/ouranix/function"
    };
    let tag_dir = if is_plural {
        "data/minecraft/tags/functions"
    } else {
        "data/minecraft/tags/function"
    };

    let stem = sanitize_stem(name);
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let filename = format!("{}_AutoBuild_MC{}_{}.zip", stem, mc_version.as_str(), ts);
    let out_path = exports_dir.join(&filename);
    let mut zw = ZipWriter::new(Cursor::new(Vec::new()));
    let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);

    // 1) pack.mcmeta (includes min_format / max_format for MC 1.21.11 & 26.3!)
    let desc = format!(
        "Ouranix Pro Auto-Build: {} ({} blocks, MC {})",
        stem,
        total_blocks,
        mc_version.as_str()
    );
    let pack_mcmeta = if pf >= 88 {
        json!({
            "pack": {
                "pack_format": pf,
                "min_format": pf,
                "max_format": pf,
                "description": desc
            }
        })
    } else {
        json!({
            "pack": {
                "pack_format": pf,
                "description": desc
            }
        })
    };
    zw.start_file("pack.mcmeta", opts)
        .map_err(|e| format!("写入 pack.mcmeta 失败: {}", e))?;
    let pack_mcmeta_str = serde_json::to_string_pretty(&pack_mcmeta)
        .map_err(|e| format!("序列化 pack.mcmeta 失败: {}", e))?;
    zw.write_all(pack_mcmeta_str.as_bytes())
        .map_err(|e| format!("写入 pack.mcmeta 内容失败: {}", e))?;

    // 2) Minecraft function tags (load.json & tick.json)
    zw.start_file(format!("{}/load.json", tag_dir), opts)
        .map_err(|e| format!("写入 load.json 失败: {}", e))?;
    zw.write_all(json!({ "values": ["ouranix:load"] }).to_string().as_bytes())
        .map_err(|e| format!("写入 load.json 内容失败: {}", e))?;

    zw.start_file(format!("{}/tick.json", tag_dir), opts)
        .map_err(|e| format!("写入 tick.json 失败: {}", e))?;
    zw.write_all(json!({ "values": ["ouranix:tick"] }).to_string().as_bytes())
        .map_err(|e| format!("写入 tick.json 内容失败: {}", e))?;

    // 3) Batch functions b_0000.mcfunction .. b_NNNN.mcfunction
    let batches: Vec<&[(i32, i32, i32, u16)]> = placements.chunks(bpt).collect();
    let total_batches = batches.len().max(1);
    let mut total_commands = 0usize;

    for (bi, chunk) in batches.iter().enumerate() {
        let cmds = emit_rle_commands(chunk, origin, &id_to_cmd);
        total_commands += cmds.len();
        let mut body = String::with_capacity(cmds.len() * 44 + 128);
        for c in &cmds {
            body.push_str(c);
            body.push('\n');
        }
        if sound_fx && (bi % 3 == 0) {
            body.push_str("playsound minecraft:block.stone.place block @a ~ ~ ~ 0.28 1.15\n");
        }
        if bi % 4 == 0 || bi + 1 == total_batches {
            let pct = (((bi + 1) as f32 / total_batches as f32) * 100.0).round() as u32;
            body.push_str(&format!(
                "title @a actionbar {{\"text\":\"[Ouranix Pro] 建筑生长中 {}% ({}/{})\",\"color\":\"gold\"}}\n",
                pct,
                bi + 1,
                total_batches
            ));
        }
        zw.start_file(format!("{}/b_{:04}.mcfunction", fn_dir, bi), opts)
            .map_err(|e| format!("写入批次函数 b_{:04} 失败: {}", bi, e))?;
        zw.write_all(body.as_bytes())
            .map_err(|e| format!("写入批次函数内容失败: {}", e))?;
    }

    // 4) O(log N) binary-tree dispatcher
    write_dispatch_tree(&mut zw, opts, fn_dir, 0, total_batches - 1, true)?;

    // 5) Core controller functions: load, tick, step, build_start, build_pause, build_stop, build_instant
    let load_tellraw = json!({
        "text": format!(
            "[Ouranix Pro] 自动生长数据包已加载: {} ({} 方块, MC {}) · 输入 /function ouranix:build_start 开始建造！",
            stem, total_blocks, mc_version.as_str()
        ),
        "color": "aqua"
    })
    .to_string();
    let load_fn = format!(
        "scoreboard objectives add ouranix_step dummy\n\
         scoreboard objectives add ouranix_run dummy\n\
         scoreboard objectives add ouranix_turbo dummy\n\
         tellraw @a {}\n",
        load_tellraw
    );
    zw.start_file(format!("{}/load.mcfunction", fn_dir), opts)
        .map_err(|e| format!("写入 load.mcfunction 失败: {}", e))?;
    zw.write_all(load_fn.as_bytes())
        .map_err(|e| format!("写入 load 内容失败: {}", e))?;

    let tick_fn = "\
execute if score #state ouranix_run matches 1 if score #state ouranix_turbo matches 0 run function ouranix:step\n\
execute if score #state ouranix_run matches 1 if score #state ouranix_turbo matches 1 run function ouranix:step_turbo\n";
    zw.start_file(format!("{}/tick.mcfunction", fn_dir), opts)
        .map_err(|e| format!("写入 tick.mcfunction 失败: {}", e))?;
    zw.write_all(tick_fn.as_bytes())
        .map_err(|e| format!("写入 tick 内容失败: {}", e))?;

    let step_fn = format!(
        "execute at @e[type=minecraft:marker,tag=ouranix_anchor,limit=1] run function ouranix:dispatch\n\
         scoreboard players add #state ouranix_step 1\n\
         execute if score #state ouranix_step matches {}.. run function ouranix:build_done\n",
        total_batches
    );
    zw.start_file(format!("{}/step.mcfunction", fn_dir), opts)
        .map_err(|e| format!("写入 step.mcfunction 失败: {}", e))?;
    zw.write_all(step_fn.as_bytes())
        .map_err(|e| format!("写入 step 内容失败: {}", e))?;

    // Turbo step runs 12 batches per tick so massive 100k+ builds finish in ~2-4 seconds without hitting maxCommandChainLength!
    let mut turbo_fn = String::new();
    for _ in 0..12 {
        turbo_fn
            .push_str("execute if score #state ouranix_run matches 1 run function ouranix:step\n");
    }
    zw.start_file(format!("{}/step_turbo.mcfunction", fn_dir), opts)
        .map_err(|e| format!("写入 step_turbo.mcfunction 失败: {}", e))?;
    zw.write_all(turbo_fn.as_bytes())
        .map_err(|e| format!("写入 step_turbo 内容失败: {}", e))?;

    let done_fn = "\
scoreboard players set #state ouranix_run 0\n\
scoreboard players set #state ouranix_turbo 0\n\
kill @e[type=minecraft:marker,tag=ouranix_anchor]\n\
playsound minecraft:entity.player.levelup master @a ~ ~ ~ 0.8 1.0\n\
title @a actionbar {\"text\":\"[Ouranix Pro] 建筑生长建造完成！\",\"color\":\"green\"}\n\
tellraw @a {\"text\":\"[Ouranix Pro] 全部方块建造完成！\",\"color\":\"green\"}\n";
    zw.start_file(format!("{}/build_done.mcfunction", fn_dir), opts)
        .map_err(|e| format!("写入 build_done.mcfunction 失败: {}", e))?;
    zw.write_all(done_fn.as_bytes())
        .map_err(|e| format!("写入 build_done 内容失败: {}", e))?;

    let est_sec = ((total_batches as f32 / 20.0) * 10.0).round() / 10.0;
    let start_tellraw = json!({
        "text": format!(
            "[Ouranix Pro] 开始逐帧生长建造 {} ({} 方块, 预计 ~{} 秒) · 暂停: /function ouranix:build_pause · 停止: /function ouranix:build_stop",
            stem, total_blocks, est_sec
        ),
        "color": "gold"
    })
    .to_string();
    let start_fn = format!(
        "kill @e[type=minecraft:marker,tag=ouranix_anchor]\n\
         summon minecraft:marker ~ ~ ~ {{Tags:[\"ouranix_anchor\"]}}\n\
         scoreboard players set #state ouranix_step 0\n\
         scoreboard players set #state ouranix_turbo 0\n\
         scoreboard players set #state ouranix_run 1\n\
         tellraw @a {}\n",
        start_tellraw
    );
    zw.start_file(format!("{}/build_start.mcfunction", fn_dir), opts)
        .map_err(|e| format!("写入 build_start.mcfunction 失败: {}", e))?;
    zw.write_all(start_fn.as_bytes())
        .map_err(|e| format!("写入 build_start 内容失败: {}", e))?;

    let pause_fn = "\
execute if score #state ouranix_run matches 1 store result score #tmp ouranix_run run scoreboard players set #state ouranix_run 2\n\
execute if score #state ouranix_run matches 0 run scoreboard players set #state ouranix_run 1\n\
execute if score #state ouranix_run matches 2 run scoreboard players set #state ouranix_run 0\n\
execute if score #state ouranix_run matches 0 run tellraw @a {\"text\":\"[Ouranix Pro] 建造已暂停，再次运行 /function ouranix:build_pause 继续\",\"color\":\"yellow\"}\n\
execute if score #state ouranix_run matches 1 run tellraw @a {\"text\":\"[Ouranix Pro] 建造已继续！\",\"color\":\"green\"}\n";
    zw.start_file(format!("{}/build_pause.mcfunction", fn_dir), opts)
        .map_err(|e| format!("写入 build_pause.mcfunction 失败: {}", e))?;
    zw.write_all(pause_fn.as_bytes())
        .map_err(|e| format!("写入 build_pause 内容失败: {}", e))?;

    let stop_fn = "\
scoreboard players set #state ouranix_run 0\n\
scoreboard players set #state ouranix_turbo 0\n\
kill @e[type=minecraft:marker,tag=ouranix_anchor]\n\
tellraw @a {\"text\":\"[Ouranix Pro] 自动建造已终止并清理锚点。\",\"color\":\"red\"}\n";
    zw.start_file(format!("{}/build_stop.mcfunction", fn_dir), opts)
        .map_err(|e| format!("写入 build_stop.mcfunction 失败: {}", e))?;
    zw.write_all(stop_fn.as_bytes())
        .map_err(|e| format!("写入 build_stop 内容失败: {}", e))?;

    // build_instant: immediate single-tick execution for <=30k commands, turbo multi-tick for mega-builds!
    let mut instant_fn = String::new();
    instant_fn.push_str("execute unless entity @e[type=minecraft:marker,tag=ouranix_anchor] run summon minecraft:marker ~ ~ ~ {Tags:[\"ouranix_anchor\"]}\n");
    if total_commands <= 30_000 {
        instant_fn.push_str("scoreboard players set #state ouranix_run 0\n");
        for bi in 0..total_batches {
            instant_fn.push_str(&format!(
                "execute at @e[type=minecraft:marker,tag=ouranix_anchor,limit=1] run function ouranix:b_{:04}\n",
                bi
            ));
        }
        instant_fn.push_str("function ouranix:build_done\n");
    } else {
        instant_fn.push_str("scoreboard players set #state ouranix_step 0\n");
        instant_fn.push_str("scoreboard players set #state ouranix_turbo 1\n");
        instant_fn.push_str("scoreboard players set #state ouranix_run 1\n");
        instant_fn.push_str("tellraw @a {\"text\":\"[Ouranix Pro] 超大建筑启用 12× 极速建造模式！\",\"color\":\"light_purple\"}\n");
    }
    zw.start_file(format!("{}/build_instant.mcfunction", fn_dir), opts)
        .map_err(|e| format!("写入 build_instant.mcfunction 失败: {}", e))?;
    zw.write_all(instant_fn.as_bytes())
        .map_err(|e| format!("写入 build_instant 内容失败: {}", e))?;

    // 6) Clean human-readable install & usage guide inside ZIP
    let readme = format!(
        "=== Ouranix Pro 游戏内自动生长动画数据包 ===\n\
         建筑名称: {}\n\
         目标版本: Minecraft Java {} (pack_format = {})\n\
         方块总数: {} (优化后 {} 条指令 · {} 帧 · 约 {} 秒)\n\
         生长顺序: {}\n\n\
         【3 步使用方法】\n\
         1. 将本 .zip 文件直接放进存档目录的 datapacks/ 文件夹 (无需解压!):\n\
            .minecraft/saves/<你的存档名>/datapacks/{}\n\
         2. 进入游戏输入 /reload\n\
         3. 飞到想建造的空地位置，输入以下命令:\n\
            /function ouranix:build_start    -> 在当前位置启动逐帧生长动画 (支持配光影 + ReplayMod 录片!)\n\
            /function ouranix:build_pause    -> 暂停 / 继续\n\
            /function ouranix:build_stop     -> 终止并清除锚点\n\
            /function ouranix:build_instant  -> 极速瞬间完整建成\n",
        stem,
        mc_version.as_str(),
        pf,
        total_blocks,
        total_commands,
        total_batches,
        est_sec,
        order_used,
        filename
    );
    zw.start_file("README_USE_IN_GAME.txt", opts)
        .map_err(|e| format!("写入 README 失败: {}", e))?;
    zw.write_all(readme.as_bytes())
        .map_err(|e| format!("写入 README 内容失败: {}", e))?;

    let zip_bytes = zw
        .finish()
        .map_err(|e| format!("封装数据包 ZIP 失败: {}", e))?
        .into_inner();
    crate::projects::write_file_atomic(&out_path, &zip_bytes, false)
        .map_err(|e| format!("原子写入数据包 ZIP 失败: {}", e))?;

    let file_size_bytes = zip_bytes.len() as u64;

    Ok(DatapackExportResult {
        path: out_path.to_string_lossy().to_string(),
        filename,
        mc_version: mc_version.as_str().to_string(),
        pack_format: pf,
        function_dir: fn_dir.to_string(),
        total_blocks,
        total_commands,
        total_batches,
        blocks_per_tick: bpt,
        estimated_duration_sec: est_sec,
        order_used,
        file_size_bytes,
        elapsed_ms: t0.elapsed().as_millis() as u64,
        commands_guide: vec![
            "/reload".to_string(),
            "/function ouranix:build_start".to_string(),
            "/function ouranix:build_pause".to_string(),
            "/function ouranix:build_stop".to_string(),
            "/function ouranix:build_instant".to_string(),
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    #[test]
    fn test_auto_build_datapack_1201_and_26_3() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let tmp = std::env::temp_dir().join("ouranix_test_v011_datapack");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        let mut w = World::new(&assets);
        w.name = "CastleGate".to_string();
        w.set_mc_version(McVersion::V26_3, false);

        // Build 2 recorded history steps including MC 26.3 poplar_planks + stone_bricks!
        w.begin_tx("Step1_Base", false);
        let stone = w.palette.get_or_insert("stone_bricks");
        for x in 0..10 {
            for z in 0..4 {
                w.set_id(x, 0, z, stone);
            }
        }
        w.commit_tx();

        w.begin_tx("Step2_PoplarRoof", false);
        let poplar = w.palette.get_or_insert("poplar_planks");
        for x in 0..10 {
            w.set_id(x, 1, 0, poplar);
        }
        w.commit_tx();

        // 1) Export for MC 26.3 -> singular `function/` dir, pack_format=121, authentic poplar_planks!
        let r26 = export_build_datapack(
            &w,
            &tmp,
            "CastleGate",
            &DatapackExportOpts {
                mc_version: McVersion::V26_3,
                blocks_per_tick: 16,
                order: "auto",
                sound_fx: true,
                bounds: None,
            },
        )
        .unwrap();
        assert_eq!(r26.pack_format, 121);
        assert_eq!(r26.function_dir, "data/ouranix/function");
        assert_eq!(r26.order_used, "history");
        assert!(
            r26.total_commands < r26.total_blocks,
            "X-axis RLE /fill should compress commands!"
        );

        let f26 = fs::File::open(&r26.path).unwrap();
        let mut z26 = zip::ZipArchive::new(f26).unwrap();
        let mut meta26 = String::new();
        z26.by_name("pack.mcmeta")
            .unwrap()
            .read_to_string(&mut meta26)
            .unwrap();
        assert!(meta26.contains("\"pack_format\": 121") && meta26.contains("\"min_format\": 121"));
        assert!(
            z26.by_name("data/minecraft/tags/function/tick.json")
                .is_ok()
        );
        assert!(
            z26.by_name("data/ouranix/function/build_start.mcfunction")
                .is_ok()
        );
        let mut last_b = String::new();
        z26.by_name(&format!(
            "data/ouranix/function/b_{:04}.mcfunction",
            r26.total_batches - 1
        ))
        .unwrap()
        .read_to_string(&mut last_b)
        .unwrap();
        assert!(
            last_b.contains("minecraft:poplar_planks"),
            "26.3 datapack must preserve poplar_planks"
        );
        assert!(last_b.contains("fill ~"), "Expected RLE fill compression");

        // 2) Export SAME world downgraded to MC 1.20.1 -> plural `functions/` dir, pack_format=15, poplar_planks downgraded!
        let r20 = export_build_datapack(
            &w,
            &tmp,
            "CastleGate",
            &DatapackExportOpts {
                mc_version: McVersion::V1_20_1,
                blocks_per_tick: 32,
                order: "layer_rise",
                sound_fx: false,
                bounds: None,
            },
        )
        .unwrap();
        assert_eq!(r20.pack_format, 15);
        assert_eq!(r20.function_dir, "data/ouranix/functions");
        let f20 = fs::File::open(&r20.path).unwrap();
        let mut z20 = zip::ZipArchive::new(f20).unwrap();
        assert!(
            z20.by_name("data/minecraft/tags/functions/tick.json")
                .is_ok()
        );
        assert!(
            z20.by_name("data/ouranix/functions/build_start.mcfunction")
                .is_ok()
        );
        let mut all_b20 = String::new();
        for bi in 0..r20.total_batches {
            z20.by_name(&format!("data/ouranix/functions/b_{:04}.mcfunction", bi))
                .unwrap()
                .read_to_string(&mut all_b20)
                .unwrap();
        }
        assert!(
            !all_b20.contains("poplar_planks"),
            "1.20.1 datapack must substitute 26.3 blocks!"
        );
        assert!(
            all_b20.contains("birch_planks"),
            "poplar_planks should downgrade cleanly to birch_planks"
        );

        // 3) Adversarial newline & Windows-reserved-name injection in build name and modded block spec!
        let evil_blk = w.palette.get_or_insert("evilmod:brick\nop @a");
        w.set_id(0, 66, 0, evil_blk);
        let r_evil = export_build_datapack(
            &w,
            &tmp,
            "CON\"}\nop @a",
            &DatapackExportOpts {
                mc_version: McVersion::V1_21_11,
                blocks_per_tick: 32,
                order: "layer_rise",
                sound_fx: false,
                bounds: None,
            },
        )
        .unwrap();
        let f_evil = fs::File::open(&r_evil.path).unwrap();
        let mut z_evil = zip::ZipArchive::new(f_evil).unwrap();
        let mut load_txt = String::new();
        z_evil
            .by_name("data/ouranix/function/load.mcfunction")
            .unwrap()
            .read_to_string(&mut load_txt)
            .unwrap();
        assert!(
            !load_txt.lines().any(|l| l.trim() == "op @a"),
            "Newline command injection leaked into load.mcfunction!"
        );
        let mut b0_txt = String::new();
        z_evil
            .by_name("data/ouranix/function/b_0000.mcfunction")
            .unwrap()
            .read_to_string(&mut b0_txt)
            .unwrap();
        assert!(
            !b0_txt.lines().any(|l| l.trim() == "op @a"),
            "Newline command injection leaked into batch mcfunction!"
        );

        let _ = fs::remove_dir_all(&tmp);
    }
}
