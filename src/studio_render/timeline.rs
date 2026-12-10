use super::*;
use crate::world::{TxRecord, World};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};

pub(super) type TimelapseStep = (String, Vec<(i32, i32, i32, u16)>);

/// Extract block-level chronological growth steps from a cloned `World` (`undo_stack` replay OR layer/radial assembly).
pub(super) struct TimelapseTimeline {
    pub(super) strategy_used: String,
    pub(super) history_steps: usize,
    pub(super) use_clip_y_fastpath: bool,
    /// Ordered list of (step_label, blocks_in_step) where each block is (x, y, z, block_id)
    pub(super) steps: Vec<TimelapseStep>,
    /// Exact starting chunks at step 0 (before step 1)
    pub(super) base_chunks: HashMap<(i32, i32), crate::world::ChunkCol>,
}

pub(super) fn prepare_timelapse_timeline(
    scratch: &mut World,
    rig: &FramingRig,
    requested_strategy: &str,
) -> TimelapseTimeline {
    let want = requested_strategy.trim().to_lowercase();
    let hist_len = scratch.undo_stack.len();
    let use_history = match want.as_str() {
        "history" => hist_len >= 1,
        "layer_rise" | "radial_bloom" => false,
        _ => hist_len >= 2, // "auto": use exact transaction stack whenever >=2 build steps exist!
    };

    let cx = rig.center[0];
    let cz = rig.center[2];

    if use_history {
        // Rewind scratch world cleanly back to step 0 (before the recorded build steps)
        while scratch.undo().is_some() {}
        let base_chunks = scratch.chunks.clone();
        let mut steps: Vec<TimelapseStep> = Vec::with_capacity(hist_len);

        while !scratch.redo_stack.is_empty() {
            let step_label = scratch
                .redo_stack
                .last()
                .map(|r| r.label().to_string())
                .unwrap_or_else(|| "建造步骤".to_string());

            // Fast extraction for BlockDeltas; snapshot diff for CompressedSnapshots!
            let is_deltas = matches!(
                scratch.redo_stack.last(),
                Some(TxRecord::BlockDeltas { .. })
            );
            if is_deltas {
                let mut changes: Vec<(i32, i32, i32, u16)> = Vec::new();
                if let Some(TxRecord::BlockDeltas { deltas, .. }) = scratch.redo_stack.last() {
                    // Collapse multiple writes to same (x,y,z) within one tx to final value
                    let mut final_map: HashMap<(i32, i32, i32), u16> =
                        HashMap::with_capacity(deltas.len());
                    for &(x, y, z, _, new_v) in deltas {
                        final_map.insert((x, y, z), new_v);
                    }
                    changes.reserve(final_map.len());
                    for ((x, y, z), v) in final_map {
                        changes.push((x, y, z, v));
                    }
                }
                let _ = scratch.redo();
                changes.sort_by_key(|&(x, y, z, _)| {
                    let dx = x as f32 - cx;
                    let dz = z as f32 - cz;
                    (y, (dx * dx + dz * dz) as i64)
                });
                if !changes.is_empty() {
                    steps.push((step_label, changes));
                }
            } else {
                // CompressedSnapshots: capture touched chunks before & after redo
                let before_chunks = scratch.chunks.clone();
                let _ = scratch.redo();
                let mut keys: HashSet<(i32, i32)> = before_chunks.keys().copied().collect();
                keys.extend(scratch.chunks.keys().copied());
                let mut changes: Vec<(i32, i32, i32, u16)> = Vec::new();
                for ck in keys {
                    let bc = before_chunks.get(&ck);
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
                            for lz in 0..16 {
                                for lx in 0..16 {
                                    let old_v = bs.map_or(0, |s| s.get(lx, ly, lz));
                                    let new_v = as_.map_or(0, |s| s.get(lx, ly, lz));
                                    if old_v != new_v {
                                        changes.push((
                                            bx0 + lx as i32,
                                            by0 + ly as i32,
                                            bz0 + lz as i32,
                                            new_v,
                                        ));
                                    }
                                }
                            }
                        }
                    }
                }
                changes.sort_by_key(|&(x, y, z, _)| {
                    let dx = x as f32 - cx;
                    let dz = z as f32 - cz;
                    (y, (dx * dx + dz * dz) as i64)
                });
                if !changes.is_empty() {
                    steps.push((step_label, changes));
                }
            }
        }

        if !steps.is_empty() {
            return TimelapseTimeline {
                strategy_used: "history".to_string(),
                history_steps: steps.len(),
                use_clip_y_fastpath: false,
                steps,
                base_chunks,
            };
        }
    }

    // Fallback / explicit architectural growth mode ("layer_rise" or "radial_bloom")
    let strat = if want == "radial_bloom" {
        "radial_bloom"
    } else {
        "layer_rise"
    };
    let total_non_air: usize = scratch.chunks.values().map(|c| c.non_air).sum();
    if strat == "layer_rise" && total_non_air > 600_000 {
        // Mega-world (>600k blocks): zero-reupload GPU clip_y vertical rise sweep!
        return TimelapseTimeline {
            strategy_used: "layer_rise_gpu_sweep".to_string(),
            history_steps: hist_len,
            use_clip_y_fastpath: true,
            steps: Vec::new(),
            base_chunks: scratch.chunks.clone(),
        };
    }

    let mut all_blocks: Vec<(i32, i32, i32, u16)> = Vec::with_capacity(total_non_air);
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
                        let id = sec.get(lx, ly, lz);
                        if id != 0 {
                            all_blocks.push((
                                bx0 + lx as i32,
                                by0 + ly as i32,
                                bz0 + lz as i32,
                                id,
                            ));
                        }
                    }
                }
            }
        }
    }
    let min_y = rig.min_y;
    if strat == "radial_bloom" {
        all_blocks.sort_by_key(|&(x, y, z, _)| {
            let dx = x as f32 - cx;
            let dz = z as f32 - cz;
            let dist = (dx * dx + dz * dz).sqrt();
            let score = ((dist * 1.35 + (y - min_y) as f32 * 0.85) * 10.0) as i64;
            (score, y)
        });
    } else {
        all_blocks.sort_by_key(|&(x, y, z, _)| {
            let dx = x as f32 - cx;
            let dz = z as f32 - cz;
            (y, (dx * dx + dz * dz) as i64)
        });
    }

    TimelapseTimeline {
        strategy_used: strat.to_string(),
        history_steps: hist_len,
        use_clip_y_fastpath: false,
        steps: vec![("建筑生长".to_string(), all_blocks)],
        base_chunks: HashMap::new(),
    }
}

fn fmt_ass_time(sec: f32) -> String {
    let cs = (sec.max(0.0) * 100.0).round() as u64;
    let h = cs / 360_000;
    let m = (cs / 6_000) % 60;
    let s = (cs / 100) % 60;
    let c = cs % 100;
    format!("{}:{:02}:{:02}.{:02}", h, m, s, c)
}

/// Write a crisp UTF-8 ASS cinema phase subtitle file from per-frame timelapse phase names!
pub(super) fn write_phase_subtitles_ass(
    exports_dir: &Path,
    rel_name: &str,
    w: u32,
    h: u32,
    fps: u32,
    frame_step_names: &[String],
) -> Result<PathBuf, String> {
    if frame_step_names.is_empty() {
        return Err("空步骤列表".to_string());
    }
    // Group consecutive frames with identical label into clean phase spans
    let mut spans: Vec<(usize, usize, String)> = Vec::new();
    let mut cur_start = 0usize;
    let mut cur_lbl = frame_step_names[0].clone();
    for (i, lbl) in frame_step_names.iter().enumerate().skip(1) {
        if lbl != &cur_lbl {
            spans.push((cur_start, i, cur_lbl));
            cur_start = i;
            cur_lbl = lbl.clone();
        }
    }
    spans.push((cur_start, frame_step_names.len(), cur_lbl));

    let font = if cfg!(target_os = "macos") {
        "PingFang SC"
    } else {
        "Microsoft YaHei"
    };
    let font_sz = if w < h {
        ((w as f32) * 0.052).round().clamp(30.0, 62.0) as u32
    } else {
        ((h as f32) * 0.044).round().clamp(24.0, 56.0) as u32
    };
    let margin_v = if w < h {
        ((h as f32) * 0.095).round() as u32
    } else {
        ((h as f32) * 0.068).round() as u32
    };
    // Crisp cinema BorderStyle=1 (solid high-contrast outline + soft drop shadow -> zero mid-line box overlap!)
    let mut ass = format!(
        "[Script Info]\nScriptType: v4.00+\nPlayResX: {}\nPlayResY: {}\nScaledBorderAndShadow: yes\n\n\
         [V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\n\
         Style: Phase,{},{},&H00FFFFFF,&H0080DEFD,&H00120E0A,&H80000000,1,0,0,0,100,100,1.6,0,1,2.6,2.2,2,36,36,{},1\n\n\
         [Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n",
        w, h, font, font_sz, margin_v
    );

    let total_p = spans.len();
    let fps_f = fps.max(1) as f32;
    for (idx, (f0, f1, label)) in spans.into_iter().enumerate() {
        let t0 = f0 as f32 / fps_f;
        let t1 = (f1 as f32 / fps_f).max(t0 + 0.35);
        let clean_lbl = label.replace('\n', " ").replace('{', "(").replace('}', ")");
        let line = format!(
            "{{\\fad(100,100)}}{{\\c&H0080DEFD&}}{:02}/{:02}  ·  {{\\c&H00FFFFFF&}}{}",
            idx + 1,
            total_p,
            clean_lbl
        );
        ass.push_str(&format!(
            "Dialogue: 0,{},{},Phase,,0,0,0,,{}\n",
            fmt_ass_time(t0),
            fmt_ass_time(t1),
            line
        ));
    }

    let full_p = exports_dir.join(rel_name);
    fs::write(&full_p, ass.as_bytes()).map_err(|e| format!("写入阶段字幕文件失败: {}", e))?;
    Ok(full_p)
}

pub(super) struct FfmpegPipeSpec<'a> {
    pub(super) ffmpeg: &'a Path,
    pub(super) encoder: &'a str,
    pub(super) w: u32,
    pub(super) h: u32,
    pub(super) fps: u32,
    pub(super) duration_sec: f32,
    pub(super) exports_dir: &'a Path,
    pub(super) out_path: &'a Path,
    pub(super) ass_rel: Option<&'a str>,
    pub(super) bgm_path: Option<&'a Path>,
    pub(super) bgm_volume: f32,
}

pub(super) fn spawn_ffmpeg_pipe(spec: &FfmpegPipeSpec<'_>) -> Result<std::process::Child, String> {
    let FfmpegPipeSpec {
        ffmpeg,
        encoder,
        w,
        h,
        fps,
        duration_sec,
        exports_dir,
        out_path,
        ass_rel,
        bgm_path,
        bgm_volume,
    } = *spec;
    let mut cmd = Command::new(ffmpeg);
    cmd.current_dir(exports_dir);
    cmd.args([
        "-y",
        "-hide_banner",
        "-loglevel",
        "error",
        "-f",
        "rawvideo",
        "-pix_fmt",
        "rgba",
        "-s",
        &format!("{}x{}", w, h),
        "-r",
        &fps.to_string(),
        "-i",
        "pipe:0",
    ]);
    let has_bgm = bgm_path.map(|p| p.is_file()).unwrap_or(false);
    if let Some(bp) = bgm_path.filter(|p| p.is_file()) {
        cmd.args(["-stream_loop", "-1", "-i"]);
        cmd.arg(bp);
    }
    if let Some(ass_file) = ass_rel {
        cmd.args(["-vf", &format!("ass={}", ass_file)]);
    }
    if has_bgm {
        cmd.args(["-map", "0:v:0", "-map", "1:a:0"]);
    }
    match encoder {
        "h264_nvenc" => {
            cmd.args([
                "-c:v",
                "h264_nvenc",
                "-preset",
                "p4",
                "-rc",
                "vbr",
                "-cq",
                "19",
                "-b:v",
                "0",
            ]);
        }
        "h264_videotoolbox" => {
            let br = if w >= 3000 {
                "32M"
            } else if w >= 1800 {
                "16M"
            } else {
                "8M"
            };
            cmd.args(["-c:v", "h264_videotoolbox", "-b:v", br]);
        }
        "mpeg4" => {
            cmd.args(["-c:v", "mpeg4", "-q:v", "3"]);
        }
        _ => {
            cmd.args(["-c:v", "libx264", "-preset", "medium", "-crf", "18"]);
        }
    }
    if has_bgm {
        let vol = bgm_volume.clamp(0.05, 2.0);
        let fade_out_dur = 1.4f32.min(duration_sec * 0.35);
        let fade_out_st = (duration_sec - fade_out_dur).max(0.2);
        let af = format!(
            "volume={:.2},afade=t=in:st=0:d=0.5,afade=t=out:st={:.2}:d={:.2}",
            vol, fade_out_st, fade_out_dur
        );
        cmd.args(["-af", &af, "-c:a", "aac", "-b:a", "192k", "-shortest"]);
    }
    cmd.args(["-pix_fmt", "yuv420p", "-movflags", "+faststart"]);
    cmd.arg(out_path);
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    cmd.spawn().map_err(|e| format!("启动 ffmpeg 失败: {}", e))
}
