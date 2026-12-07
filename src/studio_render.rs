use crate::gpu::{RenderSettings, gpu_status};
use crate::raycast::render_camera_rgba_ex;
use crate::world::{TxRecord, World};
use image::{ImageBuffer, Rgba};
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::{Instant, SystemTime, UNIX_EPOCH};
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct StudioKeyframe {
    pub cam: [f32; 3],
    pub look_at: [f32; 3],
    #[serde(default)]
    pub fov_deg: Option<f32>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct StudioRenderRequest {
    /// "poster" (4K/1080p PNG) | "orbit" (60fps 360° turntable MP4) | "timelapse" (60fps build-growth MP4) | "keyframe" (free Catmull-Rom spline camera path MP4!)
    #[serde(default = "default_mode")]
    pub mode: String,
    /// "cinematic" (volumetric god rays, soft shadows, water reflections, warm GI, 2x SSAA, HDR Bloom, Bokeh DOF, ACES) | "standard"
    #[serde(default = "default_quality")]
    pub quality: String,
    #[serde(default)]
    pub width: Option<u32>,
    #[serde(default)]
    pub height: Option<u32>,
    #[serde(default)]
    pub fps: Option<u32>,
    #[serde(default)]
    pub duration_sec: Option<f32>,
    #[serde(default)]
    pub ssaa: Option<u32>,
    /// "day" | "sunset" | "twilight" | "night" | "sweep" (continuous golden-hour -> night -> dawn cycle!)
    #[serde(default = "default_tod")]
    pub time_of_day: String,
    #[serde(default = "default_fov")]
    pub fov_deg: f32,
    #[serde(default)]
    pub cam: Option<[f32; 3]>,
    #[serde(default)]
    pub look_at: Option<[f32; 3]>,
    #[serde(default)]
    pub orbit_degrees: Option<f32>,
    #[serde(default = "default_elev")]
    pub elevation_deg: f32,
    #[serde(default = "default_dist_scale")]
    pub distance_scale: f32,
    #[serde(default = "default_one")]
    pub fog_density: f32,
    #[serde(default = "default_one")]
    pub gi_strength: f32,
    #[serde(default = "default_exposure")]
    pub exposure: f32,
    #[serde(default = "default_true")]
    pub soft_shadows: bool,
    #[serde(default = "default_true")]
    pub water_reflections: bool,
    /// Physical thin-lens Bokeh DOF aperture (0.0 = off, 0.12..0.60 = cinema / miniature tilt-shift)
    #[serde(default)]
    pub dof_aperture: f32,
    /// Focus distance in blocks (None / <=0 = auto lock onto look_at target)
    #[serde(default)]
    pub dof_focus_dist: Option<f32>,
    /// True linear pre-ACES HDR multi-scale Bloom intensity (0.0..1.5, default 0.42)
    #[serde(default = "default_bloom")]
    pub bloom_strength: f32,
    /// Dynamic Weather: "clear" | "rain" (wet puddle reflections + rain) | "snow" (frost + flakes) | "fireflies" (HDR fireflies)
    #[serde(default = "default_weather")]
    pub weather: String,
    #[serde(default = "default_one")]
    pub weather_intensity: f32,
    /// Automatically burn cinema Chinese/English phase subtitles from TxRecord step labels onto Timelapse MP4!
    #[serde(default)]
    pub phase_subtitles: bool,
    /// Optional local audio file (.mp3/.wav/.m4a/.ogg) to mux as BGM with automatic fade-in/fade-out!
    #[serde(default)]
    pub bgm_path: Option<String>,
    #[serde(default = "default_bgm_vol")]
    pub bgm_volume: f32,
    /// Optional Cinema Corner Watermark / Telemetry Pill overlay
    #[serde(default)]
    pub watermark: bool,
    #[serde(default)]
    pub watermark_text: Option<String>,
    /// Optional 2.35:1 Cinema Widescreen Letterbox Matte Bars
    #[serde(default)]
    pub letterbox: bool,
    /// Free Catmull-Rom spline camera path keyframes (used when mode == "keyframe", requires >=2 keyframes)
    #[serde(default)]
    pub keyframes: Vec<StudioKeyframe>,
    /// "auto" (uses TxRecord history if >=2 steps, else layer_rise) | "history" | "layer_rise" | "radial_bloom"
    #[serde(default = "default_strategy")]
    pub timelapse_strategy: String,
    #[serde(default)]
    pub name: Option<String>,
}

fn default_mode() -> String {
    "poster".to_string()
}
fn default_quality() -> String {
    "cinematic".to_string()
}
fn default_tod() -> String {
    "sunset".to_string()
}
fn default_weather() -> String {
    "clear".to_string()
}
fn default_fov() -> f32 {
    48.0
}
fn default_elev() -> f32 {
    26.0
}
fn default_dist_scale() -> f32 {
    1.0
}
fn default_one() -> f32 {
    1.0
}
fn default_exposure() -> f32 {
    1.08
}
fn default_bloom() -> f32 {
    0.42
}
fn default_bgm_vol() -> f32 {
    0.72
}
fn default_true() -> bool {
    true
}
fn default_strategy() -> String {
    "auto".to_string()
}

impl Default for StudioRenderRequest {
    fn default() -> Self {
        Self {
            mode: default_mode(),
            quality: default_quality(),
            width: None,
            height: None,
            fps: None,
            duration_sec: None,
            ssaa: None,
            time_of_day: default_tod(),
            fov_deg: default_fov(),
            cam: None,
            look_at: None,
            orbit_degrees: None,
            elevation_deg: default_elev(),
            distance_scale: default_dist_scale(),
            fog_density: default_one(),
            gi_strength: default_one(),
            exposure: default_exposure(),
            soft_shadows: true,
            water_reflections: true,
            dof_aperture: 0.0,
            dof_focus_dist: None,
            bloom_strength: default_bloom(),
            weather: default_weather(),
            weather_intensity: default_one(),
            phase_subtitles: false,
            bgm_path: None,
            bgm_volume: default_bgm_vol(),
            watermark: false,
            watermark_text: None,
            letterbox: false,
            keyframes: Vec::new(),
            timelapse_strategy: default_strategy(),
            name: None,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct StudioJobStatus {
    pub job_id: String,
    pub mode: String,
    pub quality: String,
    pub status: String, // "running" | "done" | "error"
    pub progress: f32,  // 0.0..=1.0
    pub frame_cur: u32,
    pub frame_total: u32,
    pub stage: String,
    pub encoder: String,
    pub filename: String,
    pub path: String,
    pub download_url: String,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub duration_sec: f32,
    pub size_mb: f64,
    pub elapsed_sec: f64,
    pub history_steps: usize,
    pub timelapse_strategy: String,
    pub gpu_renderer: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct StudioCapabilities {
    pub gpu_enabled: bool,
    pub gpu_name: String,
    pub gpu_backend: String,
    pub max_resolution: [u32; 2],
    pub ffmpeg_available: bool,
    pub ffmpeg_path: String,
    pub video_encoder: String,
    pub supported_modes: Vec<&'static str>,
}

/// Discover `ffmpeg` on PATH or common Windows WinGet / macOS Homebrew install locations.
pub fn find_ffmpeg() -> Option<PathBuf> {
    let exe_name = if cfg!(target_os = "windows") {
        "ffmpeg.exe"
    } else {
        "ffmpeg"
    };
    if let Ok(out) = Command::new(exe_name)
        .arg("-version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        && out.success()
    {
        return Some(PathBuf::from(exe_name));
    }
    let mut candidates: Vec<PathBuf> = Vec::new();
    if cfg!(target_os = "windows") {
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            candidates.push(
                PathBuf::from(&local)
                    .join("Microsoft")
                    .join("WinGet")
                    .join("Links")
                    .join("ffmpeg.exe"),
            );
        }
        candidates.push(PathBuf::from(r"C:\ffmpeg\bin\ffmpeg.exe"));
        candidates.push(PathBuf::from(r"C:\Program Files\ffmpeg\bin\ffmpeg.exe"));
    } else {
        candidates.push(PathBuf::from("/opt/homebrew/bin/ffmpeg"));
        candidates.push(PathBuf::from("/usr/local/bin/ffmpeg"));
        candidates.push(PathBuf::from("/usr/bin/ffmpeg"));
    }
    candidates.into_iter().find(|p| p.is_file())
}

/// Probe best H.264 encoder supported by this machine's `ffmpeg` + GPU (`h264_nvenc` / `h264_videotoolbox` / `libx264`).
pub fn detect_best_video_encoder(ffmpeg: &Path) -> &'static str {
    let Ok(out) = Command::new(ffmpeg)
        .args(["-hide_banner", "-encoders"])
        .output()
    else {
        return "libx264";
    };
    let text = String::from_utf8_lossy(&out.stdout);
    let gs = gpu_status();
    if cfg!(target_os = "macos") && text.contains("h264_videotoolbox") {
        return "h264_videotoolbox";
    }
    if gs.enabled && gs.vendor == 0x10DE && text.contains("h264_nvenc") {
        // Verify NVENC actually initializes on this driver with a tiny 1-frame null encode (NVENC requires >=145px width!)
        let probe = Command::new(ffmpeg)
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-f",
                "lavfi",
                "-i",
                "color=c=black:s=256x144:d=0.04",
                "-frames:v",
                "1",
                "-c:v",
                "h264_nvenc",
                "-f",
                "null",
                "-",
            ])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        if probe.map(|s| s.success()).unwrap_or(false) {
            return "h264_nvenc";
        }
    }
    if text.contains("libx264") {
        "libx264"
    } else if text.contains("mpeg4") {
        "mpeg4"
    } else {
        "libx264"
    }
}

pub fn studio_capabilities() -> StudioCapabilities {
    let gs = gpu_status();
    let ff = find_ffmpeg();
    let enc = ff
        .as_deref()
        .map(detect_best_video_encoder)
        .unwrap_or("png_zip_fallback")
        .to_string();
    StudioCapabilities {
        gpu_enabled: gs.enabled,
        gpu_name: gs.adapter_name,
        gpu_backend: gs.backend,
        max_resolution: [3840, 2160],
        ffmpeg_available: ff.is_some(),
        ffmpeg_path: ff
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_default(),
        video_encoder: enc,
        supported_modes: vec!["poster", "orbit", "timelapse", "keyframe"],
    }
}

fn sanitize_stem(raw: &str) -> String {
    let s: String = raw
        .trim()
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if s.is_empty() {
        "Ouranix_Studio".to_string()
    } else {
        s
    }
}

fn even_dim(v: u32, lo: u32, hi: u32) -> u32 {
    let c = v.clamp(lo, hi);
    (c / 2) * 2
}

struct FramingRig {
    center: [f32; 3],
    orbit_dist: f32,
    min_y: i32,
    max_y: i32,
    max_dist: f32,
}

fn compute_auto_framing(
    world: &World,
    fov_deg: f32,
    distance_scale: f32,
    aspect: f32,
) -> Result<FramingRig, String> {
    let b = world
        .info()
        .bounds
        .ok_or_else(|| "当前世界为空，无法渲染。请先建造或导入建筑！".to_string())?;
    let w = (b.max_x - b.min_x + 1).max(1) as f32;
    let h = (b.max_y - b.min_y + 1).max(1) as f32;
    let d = (b.max_z - b.min_z + 1).max(1) as f32;
    let cx = (b.min_x + b.max_x + 1) as f32 * 0.5;
    let cy = b.min_y as f32 + h * 0.44;
    let cz = (b.min_z + b.max_z + 1) as f32 * 0.5;
    let radius = ((w * 0.5).powi(2) + (h * 0.5).powi(2) + (d * 0.5).powi(2))
        .sqrt()
        .max(6.0);
    let half_fov_tan = (fov_deg.clamp(15.0, 110.0).to_radians() * 0.5)
        .tan()
        .max(0.28);
    // In 9:16 portrait mode (aspect < 1.0), horizontal FOV narrows, so widen camera distance moderately so the silhouette fills ~75% of the frame!
    let portrait_boost = if aspect < 0.95 {
        (0.76 / aspect.clamp(0.45, 0.95)).clamp(1.0, 1.28)
    } else {
        1.0
    };
    let orbit_dist = (radius * 0.86 / half_fov_tan).max(radius * 1.48)
        * portrait_boost
        * distance_scale.clamp(0.45, 2.5);
    let max_dist = (orbit_dist + radius * 3.5).clamp(256.0, 8000.0);
    Ok(FramingRig {
        center: [cx, cy, cz],
        orbit_dist,
        min_y: b.min_y,
        max_y: b.max_y,
        max_dist,
    })
}

fn orbit_camera_pos(rig: &FramingRig, look_at: [f32; 3], yaw_rad: f32, elev_deg: f32) -> [f32; 3] {
    let el = elev_deg.clamp(4.0, 76.0).to_radians();
    let horiz = rig.orbit_dist * el.cos();
    let dy = rig.orbit_dist * el.sin();
    [
        look_at[0] + horiz * yaw_rad.cos(),
        look_at[1] + dy,
        look_at[2] + horiz * yaw_rad.sin(),
    ]
}

fn build_render_settings(
    req: &StudioRenderRequest,
    default_ssaa: u32,
    time_sec: f32,
    sweep_t: Option<f32>,
) -> RenderSettings {
    let q_low = req.quality.trim().to_lowercase();
    let is_vanilla = matches!(q_low.as_str(), "vanilla" | "mc_vanilla" | "classic");
    let cinematic = !is_vanilla && q_low != "standard";
    let mut cfg = if is_vanilla {
        RenderSettings::vanilla()
    } else if cinematic {
        RenderSettings::cinematic()
    } else {
        RenderSettings::standard()
    };
    cfg.ssaa = req.ssaa.unwrap_or(default_ssaa).clamp(1, 2);
    cfg.time_sec = time_sec;
    cfg.fog_density = if is_vanilla {
        0.0
    } else {
        req.fog_density.clamp(0.0, 2.5)
    };
    cfg.gi_strength = if is_vanilla {
        0.0
    } else {
        req.gi_strength.clamp(0.0, 2.0)
    };
    cfg.exposure = if is_vanilla {
        1.0
    } else {
        req.exposure.clamp(0.5, 2.0)
    };
    cfg.sun_softness = if is_vanilla || !req.soft_shadows {
        0.0
    } else {
        0.044
    };
    cfg.water_reflections = !is_vanilla && req.water_reflections;
    cfg.dof_aperture = if is_vanilla {
        0.0
    } else {
        req.dof_aperture.clamp(0.0, 1.2)
    };
    cfg.dof_focus_dist = req.dof_focus_dist.unwrap_or(0.0).max(0.0);
    cfg.bloom_strength = if is_vanilla {
        0.0
    } else {
        req.bloom_strength.clamp(0.0, 2.0)
    };
    cfg.weather = if is_vanilla {
        "clear".to_string()
    } else {
        req.weather.clone()
    };
    cfg.weather_intensity = if is_vanilla {
        0.0
    } else {
        req.weather_intensity.clamp(0.0, 1.8)
    };

    if let Some(t) = sweep_t {
        let tod_low = req.time_of_day.trim().to_lowercase();
        let is_day_to_night = matches!(
            tod_low.as_str(),
            "day_to_night" | "dusk_transition" | "day2night"
        );
        let (elev, az) = if is_day_to_night {
            // Smooth monotonic progression: Bright Day (+0.62) -> Golden Hour (+0.16) -> Blue Hour (-0.02) -> Starlit Night (-0.24)
            let tc = t.clamp(0.0, 1.0);
            let ease = 0.55 * tc + 0.45 * (tc * tc * (3.0 - 2.0 * tc));
            let el = (0.62 - 0.86 * ease).clamp(-0.26, 0.68);
            let az_v = 0.65 + ease * 1.45;
            (el, az_v)
        } else {
            // Smooth continuous golden-hour -> sunset -> twilight -> moonlit night -> dawn -> bright day cycle!
            let ang = (t * std::f32::consts::TAU) + 0.35;
            let el = (ang.cos() * 0.62 + 0.14).clamp(-0.30, 0.82);
            let az_v = ang * 0.65 + 0.72;
            (el, az_v)
        };
        let ch = (1.0 - elev * elev).max(0.05).sqrt();
        // Shader uses U.sun for shadow direction AND U.sun.y for eval_sky_rig(4, sun.y).
        let true_dir = [ch * az.cos(), elev, ch * az.sin()];
        cfg.sun_dir_override = Some(true_dir);
        cfg.continuous_sky = true;
    }
    cfg
}

type TimelapseStep = (String, Vec<(i32, i32, i32, u16)>);

/// Extract block-level chronological growth steps from a cloned `World` (`undo_stack` replay OR layer/radial assembly).
struct TimelapseTimeline {
    strategy_used: String,
    history_steps: usize,
    use_clip_y_fastpath: bool,
    /// Ordered list of (step_label, blocks_in_step) where each block is (x, y, z, block_id)
    steps: Vec<TimelapseStep>,
    /// Exact starting chunks at step 0 (before step 1)
    base_chunks: HashMap<(i32, i32), crate::world::ChunkCol>,
}

fn prepare_timelapse_timeline(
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
fn write_phase_subtitles_ass(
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

struct FfmpegPipeSpec<'a> {
    ffmpeg: &'a Path,
    encoder: &'a str,
    w: u32,
    h: u32,
    fps: u32,
    duration_sec: f32,
    exports_dir: &'a Path,
    out_path: &'a Path,
    ass_rel: Option<&'a str>,
    bgm_path: Option<&'a Path>,
    bgm_volume: f32,
}

fn spawn_ffmpeg_pipe(spec: &FfmpegPipeSpec<'_>) -> Result<std::process::Child, String> {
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

fn update_job(
    store: &Option<Arc<RwLock<HashMap<String, StudioJobStatus>>>>,
    job_id: &str,
    f: impl FnOnce(&mut StudioJobStatus),
) {
    if let Some(map_arc) = store {
        let mut map = map_arc.write();
        if let Some(st) = map.get_mut(job_id) {
            f(st);
        }
    }
}

/// Uniform Catmull-Rom 3D cubic spline segment evaluation (tau = 0.5).
#[inline]
fn catmull_rom_3(p0: [f32; 3], p1: [f32; 3], p2: [f32; 3], p3: [f32; 3], u: f32) -> [f32; 3] {
    let u2 = u * u;
    let u3 = u2 * u;
    let mut out = [0.0f32; 3];
    for k in 0..3 {
        out[k] = 0.5
            * ((2.0 * p1[k])
                + (-p0[k] + p2[k]) * u
                + (2.0 * p0[k] - 5.0 * p1[k] + 4.0 * p2[k] - p3[k]) * u2
                + (-p0[k] + 3.0 * p1[k] - 3.0 * p2[k] + p3[k]) * u3);
    }
    out
}

/// Precomputed arc-length-parameterized Catmull-Rom camera spline for silky-smooth fly-throughs!
struct KeyframeSpline {
    kfs: Vec<StudioKeyframe>,
    default_fov: f32,
    lut_s: Vec<f32>, // normalized cumulative arc length 0..=1
    lut_u: Vec<f32>, // corresponding spline parameter 0..=(n-1)
}

impl KeyframeSpline {
    fn build(kfs: &[StudioKeyframe], default_fov: f32) -> Result<Self, String> {
        if kfs.len() < 2 {
            return Err("关键帧运镜模式至少需要 2 个视角关键帧 (keyframes.len() >= 2)".to_string());
        }
        let n_seg = kfs.len() - 1;
        let samples_per_seg = 32usize;
        let total_pts = n_seg * samples_per_seg + 1;
        let mut lut_u = Vec::with_capacity(total_pts);
        let mut lut_s = Vec::with_capacity(total_pts);
        let mut sp = Self {
            kfs: kfs.to_vec(),
            default_fov,
            lut_s: Vec::new(),
            lut_u: Vec::new(),
        };
        let mut prev_pos = sp.eval_raw_u(0.0).0;
        let mut acc_len = 0.0f32;
        lut_u.push(0.0);
        lut_s.push(0.0);
        for i in 1..total_pts {
            let u = (i as f32) / (samples_per_seg as f32);
            let pos = sp.eval_raw_u(u).0;
            let dx = pos[0] - prev_pos[0];
            let dy = pos[1] - prev_pos[1];
            let dz = pos[2] - prev_pos[2];
            acc_len += (dx * dx + dy * dy + dz * dz).sqrt().max(1e-4);
            lut_u.push(u);
            lut_s.push(acc_len);
            prev_pos = pos;
        }
        let inv = 1.0 / acc_len.max(1e-4);
        for s in &mut lut_s {
            *s *= inv;
        }
        sp.lut_s = lut_s;
        sp.lut_u = lut_u;
        Ok(sp)
    }

    fn eval_raw_u(&self, u_global: f32) -> ([f32; 3], [f32; 3], f32) {
        let n = self.kfs.len();
        let max_u = (n - 1) as f32;
        let ug = u_global.clamp(0.0, max_u);
        let seg = (ug.floor() as usize).min(n - 2);
        let u = (ug - seg as f32).clamp(0.0, 1.0);

        let get_cam = |idx: isize| -> [f32; 3] {
            if idx < 0 {
                let a = self.kfs[0].cam;
                let b = self.kfs[1].cam;
                [2.0 * a[0] - b[0], 2.0 * a[1] - b[1], 2.0 * a[2] - b[2]]
            } else if idx as usize >= n {
                let a = self.kfs[n - 1].cam;
                let b = self.kfs[n - 2].cam;
                [2.0 * a[0] - b[0], 2.0 * a[1] - b[1], 2.0 * a[2] - b[2]]
            } else {
                self.kfs[idx as usize].cam
            }
        };
        let get_look = |idx: isize| -> [f32; 3] {
            if idx < 0 {
                let a = self.kfs[0].look_at;
                let b = self.kfs[1].look_at;
                [2.0 * a[0] - b[0], 2.0 * a[1] - b[1], 2.0 * a[2] - b[2]]
            } else if idx as usize >= n {
                let a = self.kfs[n - 1].look_at;
                let b = self.kfs[n - 2].look_at;
                [2.0 * a[0] - b[0], 2.0 * a[1] - b[1], 2.0 * a[2] - b[2]]
            } else {
                self.kfs[idx as usize].look_at
            }
        };

        let i = seg as isize;
        let cam = catmull_rom_3(
            get_cam(i - 1),
            get_cam(i),
            get_cam(i + 1),
            get_cam(i + 2),
            u,
        );
        let look = catmull_rom_3(
            get_look(i - 1),
            get_look(i),
            get_look(i + 1),
            get_look(i + 2),
            u,
        );
        let f0 = self.kfs[seg].fov_deg.unwrap_or(self.default_fov);
        let f1 = self.kfs[seg + 1].fov_deg.unwrap_or(self.default_fov);
        let smooth_u = u * u * (3.0 - 2.0 * u);
        let fov = (f0 + (f1 - f0) * smooth_u).clamp(15.0, 115.0);
        (cam, look, fov)
    }

    /// Evaluate camera at normalized timeline `t` in `0.0..=1.0` with uniform velocity + gentle cinema ease-in/out!
    fn sample(&self, t: f32) -> ([f32; 3], [f32; 3], f32) {
        let tc = t.clamp(0.0, 1.0);
        // Gentle S-curve blend (65% linear cruise + 35% smoothstep ease)
        let s_target = 0.65 * tc + 0.35 * (tc * tc * (3.0 - 2.0 * tc));
        let idx = match self.lut_s.binary_search_by(|v| {
            v.partial_cmp(&s_target)
                .unwrap_or(std::cmp::Ordering::Equal)
        }) {
            Ok(i) => i,
            Err(i) => i.saturating_sub(1),
        };
        let i0 = idx.min(self.lut_s.len() - 1);
        let i1 = (i0 + 1).min(self.lut_s.len() - 1);
        let u = if i0 == i1 {
            self.lut_u[i0]
        } else {
            let denom = (self.lut_s[i1] - self.lut_s[i0]).max(1e-6);
            let frac = ((s_target - self.lut_s[i0]) / denom).clamp(0.0, 1.0);
            self.lut_u[i0] + (self.lut_u[i1] - self.lut_u[i0]) * frac
        };
        self.eval_raw_u(u)
    }
}

/// Crisp 5x7 ASCII bitmap glyph table for Cinema Corner Watermark Pill (zero font file dependency!).
fn glyph_5x7(ch: char) -> [u8; 7] {
    match ch.to_ascii_uppercase() {
        'A' => [
            0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001,
        ],
        'B' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110,
        ],
        'C' => [
            0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110,
        ],
        'D' => [
            0b11100, 0b10010, 0b10001, 0b10001, 0b10001, 0b10010, 0b11100,
        ],
        'E' => [
            0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111,
        ],
        'F' => [
            0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000,
        ],
        'G' => [
            0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01110,
        ],
        'H' => [
            0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001,
        ],
        'I' => [
            0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
        ],
        'J' => [
            0b00111, 0b00010, 0b00010, 0b00010, 0b10010, 0b10010, 0b01100,
        ],
        'K' => [
            0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001,
        ],
        'L' => [
            0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111,
        ],
        'M' => [
            0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001,
        ],
        'N' => [
            0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001,
        ],
        'O' => [
            0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110,
        ],
        'P' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000,
        ],
        'Q' => [
            0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101,
        ],
        'R' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001,
        ],
        'S' => [
            0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110,
        ],
        'T' => [
            0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100,
        ],
        'U' => [
            0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110,
        ],
        'V' => [
            0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100,
        ],
        'W' => [
            0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001,
        ],
        'X' => [
            0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001,
        ],
        'Y' => [
            0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100,
        ],
        'Z' => [
            0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111,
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
        '.' => [
            0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b01100, 0b01100,
        ],
        ',' => [
            0b00000, 0b00000, 0b00000, 0b00000, 0b00100, 0b00100, 0b01000,
        ],
        ':' => [
            0b00000, 0b01100, 0b01100, 0b00000, 0b01100, 0b01100, 0b00000,
        ],
        '-' => [
            0b00000, 0b00000, 0b00000, 0b11111, 0b00000, 0b00000, 0b00000,
        ],
        '_' => [
            0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b11111,
        ],
        '/' => [
            0b00001, 0b00010, 0b00010, 0b00100, 0b01000, 0b01000, 0b10000,
        ],
        '|' => [
            0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100,
        ],
        '+' => [
            0b00000, 0b00100, 0b00100, 0b11111, 0b00100, 0b00100, 0b00000,
        ],
        '(' => [
            0b00010, 0b00100, 0b01000, 0b01000, 0b01000, 0b00100, 0b00010,
        ],
        ')' => [
            0b01000, 0b00100, 0b00010, 0b00010, 0b00010, 0b00100, 0b01000,
        ],
        '·' | '*' => [
            0b00000, 0b00000, 0b00100, 0b01110, 0b00100, 0b00000, 0b00000,
        ],
        '#' => [
            0b01010, 0b11111, 0b01010, 0b01010, 0b11111, 0b01010, 0b00000,
        ],
        '!' => [
            0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00000, 0b00100,
        ],
        '%' => [
            0b11001, 0b11010, 0b00010, 0b00100, 0b01000, 0b01011, 0b10011,
        ],
        _ => [0b00000; 7],
    }
}

/// Apply 2.35:1 cinema widescreen letterbox matte bars (returns top/bottom bar height in pixels).
pub fn apply_cinema_letterbox(rgba: &mut [u8], w: u32, h: u32) -> u32 {
    if w < 160 || h < 90 || rgba.len() < (w as usize) * (h as usize) * 4 {
        return 0;
    }
    let active_h = ((w as f32) / 2.35).round() as u32;
    if h <= active_h + 4 {
        return 0;
    }
    let bar_h = ((h - active_h) / 2).min(h / 4);
    if bar_h == 0 {
        return 0;
    }
    let row_bytes = (w as usize) * 4;
    for y in 0..bar_h {
        let top_row = (y as usize) * row_bytes;
        let bot_row = ((h - 1 - y) as usize) * row_bytes;
        let is_rim = y + 1 == bar_h;
        let px: [u8; 4] = if is_rim {
            [28, 34, 48, 255]
        } else {
            [4, 6, 10, 255]
        };
        for x in 0..(w as usize) {
            let ti = top_row + x * 4;
            let bi = bot_row + x * 4;
            rgba[ti..ti + 4].copy_from_slice(&px);
            rgba[bi..bi + 4].copy_from_slice(&px);
        }
    }
    bar_h
}

/// Render a sleek frosted dark-glass Cinema Corner Watermark / Telemetry Pill onto an RGBA8 frame.
pub fn stamp_cinema_watermark(rgba: &mut [u8], w: u32, h: u32, text: &str) {
    stamp_cinema_watermark_ex(rgba, w, h, text, 0);
}

fn stamp_cinema_watermark_ex(rgba: &mut [u8], w: u32, h: u32, text: &str, bottom_pad: i32) {
    let clean: Vec<char> = text
        .chars()
        .map(|c| if c.is_ascii() || c == '·' { c } else { ' ' })
        .take(68)
        .collect();
    if clean.is_empty() || w < 200 || h < 120 {
        return;
    }
    let sc: i32 = if w >= 2400 {
        3
    } else if w >= 1100 {
        2
    } else {
        1
    };
    let char_adv = 6 * sc;
    let glyph_h = 7 * sc;
    let pad_x = 12 * sc;
    let pad_y = 7 * sc;
    let emblem_w = 10 * sc;
    let text_w = (clean.len() as i32) * char_adv - sc;
    let pill_w = (pad_x * 2 + emblem_w + text_w).min(w as i32 - 20);
    let pill_h = glyph_h + pad_y * 2;
    let margin = if w >= 2400 {
        40
    } else if w >= 1100 {
        24
    } else {
        14
    };
    let x0 = (w as i32 - pill_w - margin).max(4);
    let y0 = (h as i32 - pill_h - margin - bottom_pad.max(0)).max(4);
    let x1 = (x0 + pill_w).min(w as i32 - 1);
    let y1 = (y0 + pill_h).min(h as i32 - 1);
    let radius = (pill_h / 2).min(10 * sc);

    let blend_px = |buf: &mut [u8], px: i32, py: i32, cr: u8, cg: u8, cb: u8, a: f32| {
        if px < 0 || py < 0 || px >= w as i32 || py >= h as i32 {
            return;
        }
        let idx = ((py as usize) * (w as usize) + (px as usize)) * 4;
        let inv = 1.0 - a;
        buf[idx] = (buf[idx] as f32 * inv + cr as f32 * a).clamp(0.0, 255.0) as u8;
        buf[idx + 1] = (buf[idx + 1] as f32 * inv + cg as f32 * a).clamp(0.0, 255.0) as u8;
        buf[idx + 2] = (buf[idx + 2] as f32 * inv + cb as f32 * a).clamp(0.0, 255.0) as u8;
    };

    // Draw rounded dark-glass pill with subtle indigo-gold hairline border
    for py in y0..=y1 {
        for px in x0..=x1 {
            let lx = (px - x0).min(x1 - px);
            let ly = (py - y0).min(y1 - py);
            let dist_corner = if lx < radius && ly < radius {
                let dx = (radius - lx) as f32;
                let dy = (radius - ly) as f32;
                (dx * dx + dy * dy).sqrt() - radius as f32
            } else {
                -((lx.min(ly)) as f32)
            };
            if dist_corner > 0.6 {
                continue;
            }
            if dist_corner > -1.2 {
                // Translucent metallic accent rim
                blend_px(rgba, px, py, 165, 185, 255, 0.42);
            } else {
                blend_px(rgba, px, py, 10, 14, 24, 0.72);
            }
        }
    }

    // Draw glowing Ouranix Pro diamond emblem on left of pill
    let ex = x0 + pad_x + 3 * sc;
    let ey = y0 + pill_h / 2;
    let er = 3 * sc;
    for dy in -er..=er {
        for dx in -er..=er {
            let manh = dx.abs() + dy.abs();
            if manh <= er {
                let is_core = manh <= (er / 2).max(1);
                if is_core {
                    blend_px(rgba, ex + dx, ey + dy, 255, 224, 130, 0.98);
                } else {
                    blend_px(rgba, ex + dx, ey + dy, 125, 145, 255, 0.92);
                }
            }
        }
    }

    // Draw crisp scaled bitmap typography (highlight "OURANIX PRO" prefix in warm gold, rest in crisp snow white)
    let mut cx = x0 + pad_x + emblem_w;
    let cy = y0 + pad_y;
    for (ci, &ch) in clean.iter().enumerate() {
        if cx + 5 * sc >= x1 - 4 {
            break;
        }
        let rows = glyph_5x7(ch);
        let is_brand = ci < 11;
        let (tr, tg, tb) = if ch == '|' {
            (130, 148, 196)
        } else if is_brand {
            (255, 214, 128)
        } else {
            (238, 242, 252)
        };
        for (ry, &bits) in rows.iter().enumerate() {
            for rx in 0..5 {
                if (bits >> (4 - rx)) & 1 != 0 {
                    for sy in 0..sc {
                        for sx in 0..sc {
                            blend_px(
                                rgba,
                                cx + rx * sc + sx,
                                cy + (ry as i32) * sc + sy,
                                tr,
                                tg,
                                tb,
                                0.95,
                            );
                        }
                    }
                }
            }
        }
        cx += char_adv;
    }
}

/// Execute a full Render Studio job (4K Cinematic Poster PNG, 60fps Orbit MP4, 60fps Build-Growth Timelapse MP4, or Keyframe Spline Fly-Through MP4)
/// on an owned snapshot `scratch: World` so live editing is NEVER blocked!
pub fn execute_studio_render(
    mut scratch: World,
    exports_dir: &Path,
    req: &StudioRenderRequest,
    job_id: &str,
    jobs_store: Option<Arc<RwLock<HashMap<String, StudioJobStatus>>>>,
) -> Result<StudioJobStatus, String> {
    let t0 = Instant::now();
    fs::create_dir_all(exports_dir).map_err(|e| format!("创建导出目录失败: {}", e))?;

    let mode = match req.mode.trim().to_lowercase().as_str() {
        "orbit" | "turntable" => "orbit",
        "timelapse" | "growth" | "build_timelapse" => "timelapse",
        "keyframe" | "keyframes" | "flythrough" | "path" => "keyframe",
        _ => "poster",
    };
    let quality = match req.quality.trim().to_lowercase().as_str() {
        "standard" => "standard",
        "vanilla" | "mc_vanilla" | "classic" => "vanilla",
        _ => "cinematic",
    };
    let gs = gpu_status();
    let gpu_label = if gs.enabled {
        format!("{} ({})", gs.adapter_name, gs.backend)
    } else {
        "CPU Rayon Fallback".to_string()
    };

    let req_w_est = req
        .width
        .unwrap_or(if mode == "poster" { 3840 } else { 1920 }) as f32;
    let req_h_est = req
        .height
        .unwrap_or(if mode == "poster" { 2160 } else { 1080 }) as f32;
    let aspect_est = (req_w_est / req_h_est.max(1.0)).clamp(0.45, 3.0);
    let rig = compute_auto_framing(&scratch, req.fov_deg, req.distance_scale, aspect_est)?;
    let look_at = req.look_at.unwrap_or(rig.center);
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let base_stem = sanitize_stem(req.name.as_deref().unwrap_or(&scratch.name));
    let total_blocks_world = scratch.info().non_air_blocks;
    let watermark_label = req
        .watermark_text
        .as_deref()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .unwrap_or_else(|| {
            let blk_str = if total_blocks_world >= 1_000_000 {
                format!("{:.2}M", total_blocks_world as f64 / 1_000_000.0)
            } else if total_blocks_world >= 1_000 {
                format!("{:.1}K", total_blocks_world as f64 / 1_000.0)
            } else {
                format!("{}", total_blocks_world)
            };
            format!(
                "OURANIX PRO | {} · {} BLOCKS · MC {}",
                base_stem.replace('_', " "),
                blk_str,
                scratch.mc_version.as_str()
            )
        });

    // =========================================================================
    // MODE 1: 4K / High-Res Cinematic Still Poster PNG
    // =========================================================================
    if mode == "poster" {
        let w = even_dim(req.width.unwrap_or(3840), 320, 3840);
        let h = even_dim(req.height.unwrap_or(2160), 240, 2160);
        let cam = req
            .cam
            .unwrap_or_else(|| orbit_camera_pos(&rig, look_at, 0.72, req.elevation_deg));
        let poster_sweep = if matches!(
            req.time_of_day.trim().to_lowercase().as_str(),
            "sweep" | "day_to_night" | "dusk_transition" | "day2night"
        ) {
            Some(0.42)
        } else {
            None
        };
        let settings = build_render_settings(req, 2, 1.35, poster_sweep);
        let filename = format!("{}_{}x{}_{}_{}.png", base_stem, w, h, quality, ts);
        let out_path = exports_dir.join(&filename);

        update_job(&jobs_store, job_id, |s| {
            s.width = w;
            s.height = h;
            s.frame_total = 1;
            s.stage = format!(
                "正在渲染 {}×{} {} 海报 ({}x SSAA)...",
                w, h, quality, settings.ssaa
            );
            s.encoder = "png_lossless".to_string();
        });

        let store_clone = jobs_store.clone();
        let jid = job_id.to_string();
        let mut progress_cb = move |p: f32| {
            update_job(&store_clone, &jid, |s| {
                s.progress = (p * 0.94).clamp(0.0, 0.94);
                s.stage = format!("正在渲染 {}×{} 海报 ({:.0}%)...", w, h, p * 100.0);
            });
        };

        let mut rgba = render_camera_rgba_ex(
            &scratch,
            &crate::raycast::CameraView::new(
                cam,
                look_at,
                req.fov_deg,
                [w, h],
                rig.max_dist,
                &req.time_of_day,
                None,
            ),
            &settings,
            Some(&mut progress_cb),
        );
        let lb_pad = if req.letterbox {
            apply_cinema_letterbox(&mut rgba, w, h) as i32
        } else {
            0
        };
        if req.watermark {
            stamp_cinema_watermark_ex(&mut rgba, w, h, &watermark_label, lb_pad);
        }
        let img = ImageBuffer::<Rgba<u8>, Vec<u8>>::from_raw(w, h, rgba)
            .ok_or_else(|| "构造海报 RGBA 缓冲失败".to_string())?;
        let mut png_cur = Cursor::new(Vec::new());
        img.write_to(&mut png_cur, image::ImageFormat::Png)
            .map_err(|e| format!("编码 PNG 失败: {}", e))?;
        let png_bytes = png_cur.into_inner();
        fs::write(&out_path, &png_bytes).map_err(|e| format!("写入 PNG 失败: {}", e))?;
        let sz_mb = (png_bytes.len() as f64 / (1024.0 * 1024.0) * 100.0).round() / 100.0;
        let elapsed = (t0.elapsed().as_secs_f64() * 100.0).round() / 100.0;

        let final_st = StudioJobStatus {
            job_id: job_id.to_string(),
            mode: "poster".to_string(),
            quality: quality.to_string(),
            status: "done".to_string(),
            progress: 1.0,
            frame_cur: 1,
            frame_total: 1,
            stage: "渲染完成".to_string(),
            encoder: "png_lossless".to_string(),
            filename: filename.clone(),
            path: out_path.to_string_lossy().to_string(),
            download_url: format!("/api/download/{}", filename),
            width: w,
            height: h,
            fps: 0,
            duration_sec: 0.0,
            size_mb: sz_mb,
            elapsed_sec: elapsed,
            history_steps: scratch.undo_stack.len(),
            timelapse_strategy: "none".to_string(),
            gpu_renderer: gpu_label,
            error: None,
        };
        update_job(&jobs_store, job_id, |s| *s = final_st.clone());
        return Ok(final_st);
    }

    // =========================================================================
    // MODE 2, 3 & 4: 60fps Cinematic Orbit / Build-Growth Timelapse / Keyframe Spline MP4!
    // =========================================================================
    let keyframe_spline: Option<KeyframeSpline> = if mode == "keyframe" {
        Some(KeyframeSpline::build(&req.keyframes, req.fov_deg)?)
    } else {
        None
    };
    let w = even_dim(req.width.unwrap_or(1920), 320, 3840);
    let h = even_dim(req.height.unwrap_or(1080), 240, 2160);
    let fps = req.fps.unwrap_or(60).clamp(15, 60);
    let default_dur = if mode == "timelapse" { 10.0 } else { 8.0 };
    let duration_sec = req.duration_sec.unwrap_or(default_dur).clamp(2.0, 30.0);
    let total_frames = ((duration_sec * fps as f32).round() as u32).clamp(24, 1800);
    let default_ssaa = if w <= 1280 { 2 } else { 1 };
    let tod_low = req.time_of_day.trim().to_lowercase();
    let is_time_sweep = matches!(
        tod_low.as_str(),
        "sweep" | "day_to_night" | "dusk_transition" | "day2night"
    );
    let orbit_deg = req
        .orbit_degrees
        .unwrap_or(if mode == "timelapse" { 150.0 } else { 360.0 });
    let orbit_rad = orbit_deg.to_radians();

    // Prepare timeline if timelapse
    let timeline_opt = if mode == "timelapse" {
        update_job(&jobs_store, job_id, |s| {
            s.stage = "正在重建建筑生长事务时间线...".to_string();
        });
        Some(prepare_timelapse_timeline(
            &mut scratch,
            &rig,
            &req.timelapse_strategy,
        ))
    } else {
        None
    };

    let (strat_label, hist_steps) = match &timeline_opt {
        Some(tl) => (tl.strategy_used.clone(), tl.history_steps),
        None => ("none".to_string(), scratch.undo_stack.len()),
    };

    // Detect ffmpeg & encoder
    let ffmpeg_opt = find_ffmpeg();
    let (encoder_name, filename, out_path) = if let Some(ref ff) = ffmpeg_opt {
        let enc = detect_best_video_encoder(ff);
        let fname = format!("{}_{}_{}p{}fps_{}.mp4", base_stem, mode, h, fps, ts);
        (enc.to_string(), fname.clone(), exports_dir.join(&fname))
    } else {
        let fname = format!("{}_{}_frames_{}.zip", base_stem, mode, ts);
        (
            "png_zip_fallback".to_string(),
            fname.clone(),
            exports_dir.join(&fname),
        )
    };

    update_job(&jobs_store, job_id, |s| {
        s.width = w;
        s.height = h;
        s.fps = fps;
        s.duration_sec = duration_sec;
        s.frame_total = total_frames;
        s.encoder = encoder_name.clone();
        s.timelapse_strategy = strat_label.clone();
        s.history_steps = hist_steps;
        s.stage = format!(
            "开始 GPU 渲染 {} 帧 ({}×{} @ {}fps · {})",
            total_frames, w, h, fps, encoder_name
        );
    });

    // If timelapse uses block-streaming, reset scratch to step 0 and flatten weighted frame schedule!
    let mut flat_blocks: Vec<(i32, i32, i32, u16)> = Vec::new();
    let mut frame_block_targets: Vec<usize> = Vec::new();
    let mut frame_step_names: Vec<String> = Vec::new();
    let mut use_clip_sweep = false;
    let build_frames = ((total_frames as f32) * 0.82).round().max(12.0) as u32;

    if let Some(tl) = timeline_opt {
        if tl.use_clip_y_fastpath {
            use_clip_sweep = true;
        } else {
            scratch.chunks = tl.base_chunks;
            scratch.revision = scratch.revision.wrapping_add(1);

            // Compute proportional frame counts per step using sqrt(count) weighting so detail steps stay crisp!
            let weights: Vec<f64> = tl
                .steps
                .iter()
                .map(|(_, v)| (v.len().max(1) as f64).sqrt())
                .collect();
            let sum_w: f64 = weights.iter().sum::<f64>().max(1.0);
            let n_steps = tl.steps.len();
            let mut alloc: Vec<u32> = Vec::with_capacity(n_steps);
            let mut used = 0u32;
            for (i, &wt) in weights.iter().enumerate() {
                let f = if i + 1 == n_steps {
                    build_frames.saturating_sub(used).max(1)
                } else {
                    (((wt / sum_w) * build_frames as f64).round() as u32).max(1)
                };
                used += f;
                alloc.push(f);
            }
            // Flatten blocks & compute cumulative block index for each frame!
            let mut offset = 0usize;
            for ((label, mut step_blocks), n_fr) in tl.steps.into_iter().zip(alloc) {
                let cnt = step_blocks.len();
                flat_blocks.append(&mut step_blocks);
                for fi in 0..n_fr {
                    let frac = (fi + 1) as f32 / n_fr as f32;
                    let target = offset + ((cnt as f32) * frac).round() as usize;
                    frame_block_targets.push(target.min(flat_blocks.len()));
                    frame_step_names.push(label.clone());
                }
                offset += cnt;
            }
            while frame_block_targets.len() < total_frames as usize {
                frame_block_targets.push(flat_blocks.len());
                frame_step_names.push("全景定格巡航".to_string());
            }
        }
    }

    // Optional cinema phase ASS subtitles for Timelapse MP4 (crisp anti-aliased Chinese + English!)
    let mut temp_ass_path: Option<PathBuf> = None;
    let mut ass_rel_name: Option<String> = None;
    if req.phase_subtitles && mode == "timelapse" && ffmpeg_opt.is_some() {
        let sub_names: Vec<String> = if !frame_step_names.is_empty() {
            frame_step_names.clone()
        } else {
            (0..total_frames)
                .map(|fi| {
                    let frac = fi as f32 / build_frames.max(1) as f32;
                    if frac < 0.30 {
                        "地基与低层生长".to_string()
                    } else if frac < 0.68 {
                        "主体结构拔地而起".to_string()
                    } else if frac < 0.99 {
                        "屋顶与细部封顶".to_string()
                    } else {
                        "全景定格巡航".to_string()
                    }
                })
                .collect()
        };
        let rel = format!("_ouranix_sub_{}.ass", ts);
        if let Ok(p) = write_phase_subtitles_ass(exports_dir, &rel, w, h, fps, &sub_names) {
            temp_ass_path = Some(p);
            ass_rel_name = Some(rel);
        }
    }

    let bgm_pb: Option<PathBuf> = req
        .bgm_path
        .as_deref()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(|s| {
            let p = PathBuf::from(s);
            if p.is_file() { p } else { exports_dir.join(s) }
        })
        .filter(|p| p.is_file());

    // Open output sink: hardware/software ffmpeg MP4 pipe OR fallback PNG ZIP sequence!
    let mut ff_child: Option<std::process::Child> = if let Some(ref ff) = ffmpeg_opt {
        Some(spawn_ffmpeg_pipe(&FfmpegPipeSpec {
            ffmpeg: ff,
            encoder: &encoder_name,
            w,
            h,
            fps,
            duration_sec,
            exports_dir,
            out_path: &out_path,
            ass_rel: ass_rel_name.as_deref(),
            bgm_path: bgm_pb.as_deref(),
            bgm_volume: req.bgm_volume,
        })?)
    } else {
        None
    };
    let mut zip_writer: Option<ZipWriter<File>> = if ff_child.is_none() {
        let f = File::create(&out_path).map_err(|e| format!("创建帧序列 ZIP 失败: {}", e))?;
        Some(ZipWriter::new(f))
    } else {
        None
    };
    let zip_stride = (total_frames / 60).max(1);

    let mut applied_blocks = 0usize;
    let start_yaw = 0.68f32;
    let mut anim_prev_keys: std::collections::HashMap<u16, u32> = std::collections::HashMap::new();

    for fi in 0..total_frames {
        let t = if total_frames > 1 {
            fi as f32 / (total_frames - 1) as f32
        } else {
            0.0
        };
        let time_sec = fi as f32 / fps as f32;

        // Smooth growth updates for timelapse frames
        let mut frame_clip_y: Option<i32> = None;
        let mut stage_hint = match mode {
            "orbit" => "环绕运镜渲染中".to_string(),
            "keyframe" => "关键帧曲线运镜渲染中".to_string(),
            _ => "建筑生长延时渲染中".to_string(),
        };

        if mode == "timelapse" {
            if use_clip_sweep {
                let bt = (fi as f32 / build_frames.max(1) as f32).clamp(0.0, 1.0);
                let cy = rig.min_y + (((rig.max_y - rig.min_y) as f32) * bt).round() as i32;
                if bt < 0.999 {
                    frame_clip_y = Some(cy);
                    stage_hint = format!("自底向上生长 Y={}", cy);
                } else {
                    stage_hint = "全景定格巡航".to_string();
                }
            } else if let Some(&target_idx) = frame_block_targets.get(fi as usize) {
                if target_idx > applied_blocks {
                    for &(bx, by, bz, bid) in &flat_blocks[applied_blocks..target_idx] {
                        scratch.set_id(bx, by, bz, bid);
                    }
                    applied_blocks = target_idx;
                    scratch.revision = scratch.revision.wrapping_add(1);
                }
                if let Some(lbl) = frame_step_names.get(fi as usize) {
                    stage_hint = format!("生长阶段: {}", lbl);
                }
            }
        }

        // Camera path: Keyframe Catmull-Rom spline OR seamless 360° Orbit OR ease-in-out Timelapse crane!
        let (frame_cam, frame_look, frame_fov, sweep_t_val) = if let Some(ref sp) = keyframe_spline
        {
            let (kc, kl, kf) = sp.sample(t);
            (kc, kl, kf, t)
        } else {
            let cam_t = if mode == "orbit" && (orbit_deg - 360.0).abs() < 1.0 {
                fi as f32 / total_frames as f32
            } else {
                0.25 * t + 0.75 * (t * t * (3.0 - 2.0 * t))
            };
            let yaw = start_yaw + orbit_rad * cam_t;
            let elev = req.elevation_deg + 4.2 * (cam_t * std::f32::consts::TAU).sin();
            (
                orbit_camera_pos(&rig, look_at, yaw, elev),
                look_at,
                req.fov_deg,
                cam_t,
            )
        };

        let sweep_opt = if is_time_sweep {
            Some(sweep_t_val)
        } else {
            None
        };
        let settings = build_render_settings(req, default_ssaa, time_sec, sweep_opt);
        // Zero-overhead partial VRAM/palette patch of animated `.png.mcmeta` tiles (water/lava/sea_lantern/mods!)
        crate::anim_tex::apply_anim_frame_for_render(
            &mut scratch.palette,
            time_sec,
            &mut anim_prev_keys,
        );

        let mut rgba = render_camera_rgba_ex(
            &scratch,
            &crate::raycast::CameraView::new(
                frame_cam,
                frame_look,
                frame_fov,
                [w, h],
                rig.max_dist,
                &req.time_of_day,
                frame_clip_y,
            ),
            &settings,
            None,
        );
        let lb_pad = if req.letterbox {
            apply_cinema_letterbox(&mut rgba, w, h) as i32
        } else {
            0
        };
        if req.watermark {
            stamp_cinema_watermark_ex(&mut rgba, w, h, &watermark_label, lb_pad);
        }

        if let Some(ref mut child) = ff_child {
            if let Some(ref mut stdin) = child.stdin
                && let Err(e) = stdin.write_all(&rgba)
            {
                let _ = child.kill();
                return Err(format!("写入 ffmpeg 帧数据失败 (frame {}): {}", fi, e));
            }
        } else if let Some(ref mut zw) = zip_writer
            && (fi % zip_stride == 0 || fi + 1 == total_frames)
            && let Some(img) = ImageBuffer::<Rgba<u8>, Vec<u8>>::from_raw(w, h, rgba)
        {
            let mut pbuf = Cursor::new(Vec::new());
            let _ = img.write_to(&mut pbuf, image::ImageFormat::Png);
            let opts =
                SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
            let _ = zw.start_file(format!("frame_{:04}.png", fi), opts);
            let _ = zw.write_all(&pbuf.into_inner());
        }

        if fi % 4 == 0 || fi + 1 == total_frames {
            let p = ((fi + 1) as f32 / total_frames as f32 * 0.96).clamp(0.0, 0.96);
            update_job(&jobs_store, job_id, |s| {
                s.progress = p;
                s.frame_cur = fi + 1;
                s.stage = format!("{} ({}/{})", stage_hint, fi + 1, total_frames);
            });
        }
    }

    // Restore GPU VRAM animated tiles cleanly back to base frame 0
    if !anim_prev_keys.is_empty() {
        crate::anim_tex::restore_gpu_atlas_base_frames();
    }

    // Finalize video / archive cleanly
    if let Some(mut child) = ff_child {
        drop(child.stdin.take());
        update_job(&jobs_store, job_id, |s| {
            s.progress = 0.98;
            s.stage = "正在封装 MP4 视频流 (+faststart)...".to_string();
        });
        let output = child
            .wait_with_output()
            .map_err(|e| format!("等待 ffmpeg 完成失败: {}", e))?;
        if let Some(ref ap) = temp_ass_path {
            let _ = fs::remove_file(ap);
        }
        if !output.status.success() {
            let stderr_s = String::from_utf8_lossy(&output.stderr);
            return Err(format!(
                "ffmpeg 编码失败 ({}): {}",
                output.status,
                stderr_s.trim()
            ));
        }
    } else if let Some(zw) = zip_writer {
        if let Some(ref ap) = temp_ass_path {
            let _ = fs::remove_file(ap);
        }
        zw.finish()
            .map_err(|e| format!("完成 ZIP 帧包失败: {}", e))?;
    }

    let sz_mb = fs::metadata(&out_path)
        .map(|m| (m.len() as f64 / (1024.0 * 1024.0) * 100.0).round() / 100.0)
        .unwrap_or(0.0);
    let elapsed = (t0.elapsed().as_secs_f64() * 100.0).round() / 100.0;

    let final_st = StudioJobStatus {
        job_id: job_id.to_string(),
        mode: mode.to_string(),
        quality: quality.to_string(),
        status: "done".to_string(),
        progress: 1.0,
        frame_cur: total_frames,
        frame_total: total_frames,
        stage: "成片导出完成".to_string(),
        encoder: encoder_name,
        filename: filename.clone(),
        path: out_path.to_string_lossy().to_string(),
        download_url: format!("/api/download/{}", filename),
        width: w,
        height: h,
        fps,
        duration_sec,
        size_mb: sz_mb,
        elapsed_sec: elapsed,
        history_steps: hist_steps,
        timelapse_strategy: strat_label,
        gpu_renderer: gpu_label,
        error: None,
    };
    update_job(&jobs_store, job_id, |s| *s = final_st.clone());
    Ok(final_st)
}

// =============================================================================
// Universal In-Game Camera Path Exporter (ReplayMod / CineDirector / Vanilla .mcfunction)
// =============================================================================

fn default_path_duration() -> f32 {
    12.0
}
fn default_path_fps() -> u32 {
    30
}
fn default_path_format() -> String {
    "all".to_string()
}

#[derive(Debug, Clone, Deserialize)]
pub struct CameraPathExportRequest {
    #[serde(default)]
    pub keyframes: Vec<StudioKeyframe>,
    #[serde(default = "default_path_duration")]
    pub duration_sec: f32,
    #[serde(default = "default_path_fps")]
    pub fps: u32,
    /// "all" (zip bundle) | "replaymod" | "cinedirector" | "mcfunction"
    #[serde(default = "default_path_format")]
    pub format: String,
    #[serde(default)]
    pub fov_deg: Option<f32>,
    #[serde(default)]
    pub name: Option<String>,
}

impl Default for CameraPathExportRequest {
    fn default() -> Self {
        Self {
            keyframes: Vec::new(),
            duration_sec: default_path_duration(),
            fps: default_path_fps(),
            format: default_path_format(),
            fov_deg: None,
            name: None,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct CameraPathExportResult {
    pub format: String,
    pub filename: String,
    pub path: String,
    pub download_url: String,
    pub keyframe_count: usize,
    pub sampled_points: usize,
    pub duration_sec: f32,
    pub fps: u32,
    pub files_included: Vec<String>,
    pub usage_hint: String,
}

#[derive(Debug, Clone, Serialize)]
struct CameraSamplePoint {
    t_sec: f32,
    time_ms: u64,
    x: f32,
    y: f32,
    z: f32,
    yaw: f32,
    pitch: f32,
    roll: f32,
    fov_deg: f32,
}

/// Convert a world camera position + look_at target into Minecraft Java `(yaw_deg, pitch_deg)`.
/// MC Java convention: `yaw = 0°` faces `+Z` (South), `-90°` faces `+X` (East), `90°` faces `-X` (West),
/// `pitch = -90°` looks straight up (`+Y`), `+90°` looks straight down (`-Y`).
pub fn cam_look_to_mc_yaw_pitch(cam: [f32; 3], look_at: [f32; 3]) -> (f32, f32) {
    let dx = look_at[0] - cam[0];
    let dy = look_at[1] - cam[1];
    let dz = look_at[2] - cam[2];
    let len = (dx * dx + dy * dy + dz * dz).sqrt().max(1e-6);
    let nx = dx / len;
    let ny = (dy / len).clamp(-1.0, 1.0);
    let nz = dz / len;
    let yaw = (-nx).atan2(nz).to_degrees();
    let pitch = (-ny).asin().to_degrees();
    (yaw, pitch)
}

fn unwrap_yaw_deg(prev_yaw: f32, raw_yaw: f32) -> f32 {
    let mut delta = raw_yaw - prev_yaw;
    while delta > 180.0 {
        delta -= 360.0;
    }
    while delta < -180.0 {
        delta += 360.0;
    }
    prev_yaw + delta
}

fn round3(v: f32) -> f64 {
    ((v as f64) * 1000.0).round() / 1000.0
}

fn auto_orbit_keyframes(world: &World, fov_deg: f32) -> Result<Vec<StudioKeyframe>, String> {
    let rig = compute_auto_framing(world, fov_deg, 1.0, 16.0 / 9.0)?;
    let elevs = [22.0f32, 34.0, 24.0, 14.0, 28.0];
    let mut kfs = Vec::with_capacity(elevs.len());
    let start_yaw = 0.68f32;
    for (i, &el) in elevs.iter().enumerate() {
        let frac = i as f32 / (elevs.len() - 1) as f32;
        let yaw = start_yaw + frac * std::f32::consts::TAU * 0.85;
        let cam = orbit_camera_pos(&rig, rig.center, yaw, el);
        kfs.push(StudioKeyframe {
            cam,
            look_at: rig.center,
            fov_deg: Some(fov_deg),
        });
    }
    Ok(kfs)
}

fn sample_camera_spline(
    spline: &KeyframeSpline,
    duration_sec: f32,
    sample_count: usize,
) -> Vec<CameraSamplePoint> {
    let n = sample_count.max(2);
    let mut pts = Vec::with_capacity(n);
    let mut prev_yaw: Option<f32> = None;
    for i in 0..n {
        let t = i as f32 / (n - 1) as f32;
        let (cam, look, fov) = spline.sample(t);
        let (raw_yaw, pitch) = cam_look_to_mc_yaw_pitch(cam, look);
        let yaw = match prev_yaw {
            Some(py) => unwrap_yaw_deg(py, raw_yaw),
            None => raw_yaw,
        };
        prev_yaw = Some(yaw);
        let t_sec = t * duration_sec;
        pts.push(CameraSamplePoint {
            t_sec,
            time_ms: (t_sec * 1000.0).round() as u64,
            x: cam[0],
            y: cam[1],
            z: cam[2],
            yaw,
            pitch,
            roll: 0.0,
            fov_deg: fov,
        });
    }
    pts
}

fn build_replaymod_json(
    preset_name: &str,
    kfs: &[StudioKeyframe],
    spline: &KeyframeSpline,
    duration_sec: f32,
) -> String {
    // Emit smooth dense ReplayMod position/rotation keyframes (1..2 per second, minimum keyframe count)
    let n_keys = ((duration_sec * 1.5).round() as usize).clamp(kfs.len().max(2), 48);
    let samples = sample_camera_spline(spline, duration_sec, n_keys);
    let pos_keyframes: Vec<serde_json::Value> = samples
        .iter()
        .map(|s| {
            serde_json::json!({
                "time": s.time_ms,
                "properties": {
                    "camera:position": [round3(s.x), round3(s.y), round3(s.z)],
                    "camera:rotation": [round3(s.yaw), round3(s.pitch), round3(s.roll)]
                }
            })
        })
        .collect();
    let duration_ms = (duration_sec * 1000.0).round() as u64;
    let payload = serde_json::json!({
        "": {
            "name": preset_name,
            "generator": "Ouranix Camera Path Exporter",
            "timelines": {
                "position": {
                    "segments": vec![0; pos_keyframes.len().saturating_sub(1)],
                    "interpolators": [
                        {
                            "type": {
                                "type": "catmull-rom-spline",
                                "alpha": 0.5
                            },
                            "properties": ["camera:position", "camera:rotation"]
                        }
                    ],
                    "keyframes": pos_keyframes
                },
                "time": {
                    "segments": [0],
                    "interpolators": [
                        {
                            "type": "linear",
                            "properties": ["timestamp"]
                        }
                    ],
                    "keyframes": [
                        { "time": 0, "properties": { "timestamp": 0 } },
                        { "time": duration_ms, "properties": { "timestamp": duration_ms } }
                    ]
                }
            }
        }
    });
    serde_json::to_string_pretty(&payload).unwrap_or_else(|_| "{}".to_string())
}

fn build_cinedirector_json(
    preset_name: &str,
    kfs: &[StudioKeyframe],
    samples: &[CameraSamplePoint],
    duration_sec: f32,
    fps: u32,
) -> String {
    let mut ctrl_kfs = Vec::with_capacity(kfs.len());
    let mut prev_yaw: Option<f32> = None;
    for (idx, kf) in kfs.iter().enumerate() {
        let t_frac = if kfs.len() > 1 {
            idx as f32 / (kfs.len() - 1) as f32
        } else {
            0.0
        };
        let (raw_yaw, pitch) = cam_look_to_mc_yaw_pitch(kf.cam, kf.look_at);
        let yaw = match prev_yaw {
            Some(py) => unwrap_yaw_deg(py, raw_yaw),
            None => raw_yaw,
        };
        prev_yaw = Some(yaw);
        ctrl_kfs.push(serde_json::json!({
            "index": idx,
            "time_sec": round3(t_frac * duration_sec),
            "position": [round3(kf.cam[0]), round3(kf.cam[1]), round3(kf.cam[2])],
            "look_at": [round3(kf.look_at[0]), round3(kf.look_at[1]), round3(kf.look_at[2])],
            "rotation": { "yaw": round3(yaw), "pitch": round3(pitch), "roll": 0.0 },
            "fov_deg": round3(kf.fov_deg.unwrap_or(48.0))
        }));
    }
    let sample_rows: Vec<serde_json::Value> = samples
        .iter()
        .map(|s| {
            serde_json::json!({
                "t": round3(s.t_sec),
                "pos": [round3(s.x), round3(s.y), round3(s.z)],
                "yaw": round3(s.yaw),
                "pitch": round3(s.pitch),
                "roll": 0.0,
                "fov": round3(s.fov_deg)
            })
        })
        .collect();
    let payload = serde_json::json!({
        "schema": "ouranix.camera_path.v1",
        "compatible_with": ["CineDirector", "CameraUtils", "Blender Python Import"],
        "name": preset_name,
        "coordinate_system": "minecraft_java_y_up",
        "interpolation": "catmull_rom_arclength",
        "duration_sec": round3(duration_sec),
        "fps": fps,
        "keyframes": ctrl_kfs,
        "samples": sample_rows
    });
    serde_json::to_string_pretty(&payload).unwrap_or_else(|_| "{}".to_string())
}

fn build_vanilla_mcfunction(
    preset_name: &str,
    spline: &KeyframeSpline,
    duration_sec: f32,
) -> String {
    // Pure Vanilla 20 TPS Spectator tick-driven camera spline (works across MC 1.20.1 - 26.3, zero mods!)
    let total_ticks = ((duration_sec * 20.0).round() as usize).clamp(20, 2400);
    let samples = sample_camera_spline(spline, duration_sec, total_ticks);
    let mut out = String::with_capacity(samples.len() * 88 + 512);
    out.push_str(&format!(
        "# Ouranix In-Game Vanilla Camera Flythrough: {}\n",
        preset_name
    ));
    out.push_str(&format!(
        "# Duration: {:.2}s ({} ticks @ 20 TPS) | Compatible: Minecraft Java 1.20.1 - 26.3 (No Mods Required)\n",
        duration_sec,
        samples.len()
    ));
    out.push_str("# Setup once in-game:\n");
    out.push_str("#   /scoreboard objectives add ouranix_cam dummy\n");
    out.push_str("#   /gamemode spectator @p\n");
    out.push_str("#   /scoreboard players set @p ouranix_cam 0\n");
    out.push_str("# Then run this function every tick (Repeating Always-Active Command Block or tick.json).\n\n");
    for (tick, s) in samples.iter().enumerate() {
        out.push_str(&format!(
            "execute as @a[scores={{ouranix_cam={}}}] run tp @s {:.3} {:.3} {:.3} {:.2} {:.2}\n",
            tick, s.x, s.y, s.z, s.yaw, s.pitch
        ));
    }
    let last_tick = samples.len().saturating_sub(1);
    out.push_str(&format!(
        "scoreboard players add @a[scores={{ouranix_cam=0..{}}}] ouranix_cam 1\n",
        last_tick
    ));
    out
}

/// Export an arc-length Catmull-Rom camera spline for direct in-game shader filming
/// (ReplayMod Timeline JSON, CineDirector/CameraUtils JSON, and/or zero-mod Vanilla `.mcfunction`).
pub fn export_camera_path(
    req: &CameraPathExportRequest,
    world_opt: Option<&World>,
    exports_dir: &Path,
) -> Result<CameraPathExportResult, String> {
    fs::create_dir_all(exports_dir).map_err(|e| format!("创建导出目录失败: {}", e))?;
    let default_fov = req.fov_deg.unwrap_or(48.0).clamp(15.0, 115.0);
    let kfs: Vec<StudioKeyframe> = if req.keyframes.len() >= 2 {
        req.keyframes.clone()
    } else if let Some(w) = world_opt {
        auto_orbit_keyframes(w, default_fov)?
    } else {
        return Err(
            "导出游戏内运镜轨道至少需要 2 个关键帧（或提供非空世界自动生成环绕轨道）".to_string(),
        );
    };
    let spline = KeyframeSpline::build(&kfs, default_fov)?;
    let duration_sec = req.duration_sec.clamp(2.0, 120.0);
    let fps = req.fps.clamp(10, 60);
    let sample_count = ((duration_sec * fps as f32).round() as usize).clamp(12, 3600);
    let samples = sample_camera_spline(&spline, duration_sec, sample_count);

    let world_name = world_opt
        .map(|w| w.name.as_str())
        .unwrap_or("Ouranix_Scene");
    let stem = sanitize_stem(req.name.as_deref().unwrap_or(world_name));
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let fmt = match req.format.trim().to_lowercase().as_str() {
        "replaymod" | "replay" => "replaymod",
        "cinedirector" | "cine" | "json" => "cinedirector",
        "mcfunction" | "vanilla" | "datapack" => "mcfunction",
        _ => "all",
    };

    let replay_json = build_replaymod_json(&stem, &kfs, &spline, duration_sec);
    let cine_json = build_cinedirector_json(&stem, &kfs, &samples, duration_sec, fps);
    let mcf_text = build_vanilla_mcfunction(&stem, &spline, duration_sec);

    let (filename, files_included, usage_hint) = match fmt {
        "replaymod" => {
            let fname = format!("{}_replaymod_path_{}.json", stem, ts);
            fs::write(exports_dir.join(&fname), replay_json.as_bytes())
                .map_err(|e| format!("写入 ReplayMod 轨道失败: {}", e))?;
            (
                fname.clone(),
                vec![fname],
                "在 Minecraft ReplayMod 中打开 Keyframe Repository 导入此 JSON，即可搭配任意光影（Iris/BSL/Complementary/Bliss）实拍电影级成片。".to_string(),
            )
        }
        "cinedirector" => {
            let fname = format!("{}_cinedirector_path_{}.json", stem, ts);
            fs::write(exports_dir.join(&fname), cine_json.as_bytes())
                .map_err(|e| format!("写入 CineDirector 轨道失败: {}", e))?;
            (
                fname.clone(),
                vec![fname],
                "包含原始控制点与逐帧 Catmull-Rom 采样（x/y/z/yaw/pitch/fov），可直接导入 CineDirector、CameraUtils 或 Blender 脚本。".to_string(),
            )
        }
        "mcfunction" => {
            let fname = format!("{}_camera_flythrough_{}.mcfunction", stem, ts);
            fs::write(exports_dir.join(&fname), mcf_text.as_bytes())
                .map_err(|e| format!("写入 Vanilla mcfunction 轨道失败: {}", e))?;
            (
                fname.clone(),
                vec![fname],
                "零 Mod 纯原版 20 TPS 旁观者自动运镜脚本：新建计分板 ouranix_cam 置 0 后，在循环命令方块或 tick.json 中每刻执行即可流畅飞行。".to_string(),
            )
        }
        _ => {
            let fname = format!("{}_camera_path_bundle_{}.zip", stem, ts);
            let out_path = exports_dir.join(&fname);
            let f = File::create(&out_path).map_err(|e| format!("创建轨道打包 ZIP 失败: {}", e))?;
            let mut zw = ZipWriter::new(f);
            let opts =
                SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
            let f_replay = format!("{}_replaymod_timeline.json", stem);
            let f_cine = format!("{}_cinedirector_spline.json", stem);
            let f_mcf = format!("{}_vanilla_flythrough.mcfunction", stem);
            let readme = format!(
                "Ouranix In-Game Camera Path Bundle ({})\n\
                 ==========================================\n\
                 Duration: {:.2}s | Control Keyframes: {} | Dense Samples: {} (@ {} fps)\n\n\
                 1. {} -> Import into ReplayMod Keyframe Repository for Iris/OptiFine shader filming.\n\
                 2. {} -> Catmull-Rom spline + dense samples for CineDirector / CameraUtils / Blender.\n\
                 3. {} -> Zero-mod Vanilla Spectator 20 TPS /tp flythrough (MC 1.20.1 - 26.3).\n",
                stem,
                duration_sec,
                kfs.len(),
                samples.len(),
                fps,
                f_replay,
                f_cine,
                f_mcf
            );
            for (name, content) in [
                (f_replay.as_str(), replay_json.as_bytes()),
                (f_cine.as_str(), cine_json.as_bytes()),
                (f_mcf.as_str(), mcf_text.as_bytes()),
                ("README.txt", readme.as_bytes()),
            ] {
                zw.start_file(name, opts)
                    .map_err(|e| format!("ZIP 写入条目 {} 失败: {}", name, e))?;
                zw.write_all(content)
                    .map_err(|e| format!("ZIP 写入内容 {} 失败: {}", name, e))?;
            }
            zw.finish()
                .map_err(|e| format!("封装轨道 ZIP 失败: {}", e))?;
            (
                fname,
                vec![f_replay, f_cine, f_mcf, "README.txt".to_string()],
                "已打包 ReplayMod 时间轴 JSON、CineDirector 曲线 JSON 与零 Mod 原版 .mcfunction 运镜脚本，可在游戏内搭配光影直接实拍！".to_string(),
            )
        }
    };

    let full_path = exports_dir.join(&filename);
    Ok(CameraPathExportResult {
        format: fmt.to_string(),
        filename: filename.clone(),
        path: full_path.to_string_lossy().to_string(),
        download_url: format!("/api/download/{}", filename),
        keyframe_count: kfs.len(),
        sampled_points: samples.len(),
        duration_sec,
        fps,
        files_included,
        usage_hint,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_studio_timelapse_history_replay_and_poster() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        crate::gpu::init_gpu(&assets, true);
        let tmp = std::env::temp_dir().join("ouranix_test_v011_studio");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        // Build a miniature 3-step pavilion with water moat & lantern so undo_stack has 3 real steps!
        let mut w = World::new(&assets);
        w.name = "StudioPavilion".to_string();
        let stone = w.palette.get_or_insert("stone_bricks");
        let oak = w.palette.get_or_insert("oak_planks");
        let water = w.palette.get_or_insert("water");
        let lantern = w.palette.get_or_insert("lantern");

        // Step 1: Foundation & water reflection pool
        w.begin_tx("地基与水池", false);
        for x in -6..=6 {
            for z in -6..=6 {
                w.set_id(x, 63, z, if z > 1 { water } else { stone });
            }
        }
        w.commit_tx();

        // Step 2: Pillars
        w.begin_tx("立柱结构", false);
        for &(px, pz) in &[(-4, -4), (4, -4), (-4, 0), (4, 0)] {
            for y in 64..=69 {
                w.set_id(px, y, pz, stone);
            }
        }
        w.commit_tx();

        // Step 3: Roof & warm lantern
        w.begin_tx("屋顶与灯笼", false);
        for x in -5..=5 {
            for z in -5..=1 {
                w.set_id(x, 70, z, oak);
            }
        }
        w.set_id(0, 69, -2, lantern);
        w.commit_tx();

        assert_eq!(w.undo_stack.len(), 3);

        // 1. Cinematic Poster test (640x360, 2x SSAA)
        let req_p = StudioRenderRequest {
            mode: "poster".into(),
            quality: "cinematic".into(),
            width: Some(640),
            height: Some(360),
            ssaa: Some(2),
            time_of_day: "sunset".into(),
            ..Default::default()
        };
        let res_p =
            execute_studio_render(w.clone_for_studio(false), &tmp, &req_p, "test-poster", None)
                .unwrap();
        assert_eq!(res_p.status, "done");
        assert!(Path::new(&res_p.path).is_file());

        // 2. Build-Growth Timelapse test using real TxRecord history (2 seconds @ 15fps = 30 frames)
        let req_tl = StudioRenderRequest {
            mode: "timelapse".into(),
            quality: "cinematic".into(),
            width: Some(640),
            height: Some(360),
            fps: Some(15),
            duration_sec: Some(2.0),
            ssaa: Some(1),
            time_of_day: "sweep".into(),
            timelapse_strategy: "auto".into(),
            ..Default::default()
        };
        let res_tl =
            execute_studio_render(w.clone_for_studio(true), &tmp, &req_tl, "test-tl", None)
                .unwrap();
        assert_eq!(res_tl.status, "done");
        assert_eq!(res_tl.timelapse_strategy, "history");
        assert_eq!(res_tl.history_steps, 3);
        assert!(Path::new(&res_tl.path).is_file());
        assert!(fs::metadata(&res_tl.path).unwrap().len() > 2048);

        // Live world must remain 100% untouched!
        assert_eq!(w.undo_stack.len(), 3);
        assert_eq!(w.get_id(0, 69, -2), lantern);

        // Optional visual inspection export when OURANIX_VERIFY_STUDIO_DIR is set
        if let Ok(vdir_s) = std::env::var("OURANIX_VERIFY_STUDIO_DIR") {
            let vdir = PathBuf::from(vdir_s);
            let _ = fs::create_dir_all(&vdir);
            let mut scene = World::new(&assets);
            scene.name = "LakesidePavilion".to_string();
            let sb = scene.palette.get_or_insert("stone_bricks");
            let pd = scene.palette.get_or_insert("polished_deepslate");
            let dt = scene
                .palette
                .get_or_insert("deepslate_tile_stairs[facing=north,half=bottom]");
            let dt_s = scene
                .palette
                .get_or_insert("deepslate_tile_stairs[facing=south,half=bottom]");
            let oak = scene.palette.get_or_insert("oak_planks");
            let sp = scene.palette.get_or_insert("spruce_log[axis=y]");
            let water = scene.palette.get_or_insert("water");
            let grass = scene.palette.get_or_insert("grass_block");
            let sand = scene.palette.get_or_insert("sand");
            let leaves = scene.palette.get_or_insert("oak_leaves[persistent=true]");
            let lant = scene.palette.get_or_insert("lantern[hanging=true]");
            let glow = scene.palette.get_or_insert("ochre_froglight");
            let glass = scene.palette.get_or_insert("glass_pane");

            // Step 1: Lakeside terrain & canal water
            scene.begin_tx("地形与镜面运河", false);
            for x in -18..=18 {
                for z in -16..=18 {
                    if z > 4 {
                        scene.set_id(x, 60, z, sand);
                        scene.set_id(x, 61, z, water);
                        scene.set_id(x, 62, z, water);
                        scene.set_id(x, 63, z, water);
                    } else {
                        scene.set_id(x, 62, z, sb);
                        scene.set_id(x, 63, z, if x.abs() <= 10 && z >= -10 { sb } else { grass });
                    }
                }
            }
            scene.commit_tx();

            // Step 2: Colonnade pillars & Gothic arches (for Tyndall sunbeams!)
            scene.begin_tx("石柱与连拱廊", false);
            for &(px, pz) in &[
                (-8, -8),
                (-4, -8),
                (0, -8),
                (4, -8),
                (8, -8),
                (-8, 2),
                (-4, 2),
                (4, 2),
                (8, 2),
                (-8, -3),
                (8, -3),
            ] {
                for y in 64..=72 {
                    scene.set_id(px, y, pz, if y == 64 || y == 72 { pd } else { sb });
                }
            }
            // Side walls with arched openings & warm interior floor
            for x in -7..=7 {
                for z in -7..=1 {
                    scene.set_id(x, 64, z, oak);
                }
            }
            for x in -8..=8 {
                scene.set_id(x, 73, 2, pd);
                scene.set_id(x, 73, -8, pd);
                if x.abs() == 2 || x.abs() == 6 {
                    scene.set_id(x, 72, 2, sb);
                    scene.set_id(x, 72, -8, sb);
                }
            }
            for z in -8..=2 {
                scene.set_id(-8, 73, z, pd);
                scene.set_id(8, 73, z, pd);
                if z == -5 || z == -1 {
                    for y in 65..=70 {
                        scene.set_id(-8, y, z, glass);
                        scene.set_id(8, y, z, glass);
                    }
                }
            }
            scene.commit_tx();

            // Step 3: Pitched dark deepslate roof + spire + courtyard oak trees
            scene.begin_tx("深板岩坡顶与林荫", false);
            for step in 0..=6 {
                let y = 74 + step;
                let z_f = 3 - step;
                let z_b = -9 + step;
                for x in -9..=9 {
                    if z_f >= z_b {
                        scene.set_id(x, y, z_f, dt);
                        scene.set_id(x, y, z_b, dt_s);
                        if step > 0 {
                            for zi in (z_b + 1)..z_f {
                                if x.abs() == 8 {
                                    scene.set_id(x, y, zi, oak);
                                }
                            }
                        }
                    }
                }
            }
            // Two flanking trees for dappled soft shadows!
            for &(tx, tz) in &[(-14, 0), (14, -1)] {
                for y in 64..=70 {
                    scene.set_id(tx, y, tz, sp);
                }
                for dy in 0..=3 {
                    let r = 3 - dy / 2;
                    for dx in -r..=r {
                        for dz in -r..=r {
                            if dx * dx + dz * dz <= r * r + 1 {
                                scene.set_id(tx + dx, 69 + dy, tz + dz, leaves);
                            }
                        }
                    }
                }
            }
            scene.commit_tx();

            // Step 4: Warm lanterns & glowing hearth (for GI & water reflections!)
            scene.begin_tx("暖光灯笼与氛围照明", false);
            for &(lx, ly, lz) in &[
                (-4, 71, 2),
                (4, 71, 2),
                (0, 72, -3),
                (-4, 68, -4),
                (4, 68, -4),
            ] {
                scene.set_id(lx, ly, lz, lant);
            }
            scene.set_id(0, 65, -3, glow);
            scene.set_id(-6, 65, 3, lant);
            scene.set_id(6, 65, 3, lant);
            scene.commit_tx();

            let cam_hero = [18.0, 72.5, 22.0];
            let look_hero = [0.0, 69.5, -2.0];
            // A) Standard Sunset (before)
            let std_png = crate::raycast::render_camera_png(
                &scene,
                &crate::raycast::CameraView::new(
                    cam_hero,
                    look_hero,
                    48.0,
                    [1280, 720],
                    400.0,
                    "sunset",
                    None,
                ),
            );
            fs::write(vdir.join("01_standard_sunset.png"), &std_png).unwrap();
            // B) Cinematic Sunset (2x SSAA, volumetric god rays, soft shadows, water reflections, warm GI)
            let cin_cfg = RenderSettings::cinematic();
            let cin_sun = crate::raycast::render_camera_png_ex(
                &scene,
                &crate::raycast::CameraView::new(
                    cam_hero,
                    look_hero,
                    48.0,
                    [1280, 720],
                    400.0,
                    "sunset",
                    None,
                ),
                &cin_cfg,
                None,
            );
            fs::write(vdir.join("02_cinematic_sunset.png"), &cin_sun).unwrap();
            // C) Cinematic Bright Day
            let cin_day = crate::raycast::render_camera_png_ex(
                &scene,
                &crate::raycast::CameraView::new(
                    cam_hero,
                    look_hero,
                    48.0,
                    [1280, 720],
                    400.0,
                    "day",
                    None,
                ),
                &cin_cfg,
                None,
            );
            fs::write(vdir.join("03_cinematic_day.png"), &cin_day).unwrap();
            // D) Cinematic Warm Lantern Night (with True Pre-ACES HDR Bloom!)
            let cin_night = crate::raycast::render_camera_png_ex(
                &scene,
                &crate::raycast::CameraView::new(
                    cam_hero,
                    look_hero,
                    48.0,
                    [1280, 720],
                    400.0,
                    "night",
                    None,
                ),
                &cin_cfg,
                None,
            );
            fs::write(vdir.join("04_cinematic_night.png"), &cin_night).unwrap();
            // E) Backlit Tyndall God Rays shot looking across the canal & colonnade toward the low golden sun!
            let mut gr_cfg = RenderSettings::cinematic();
            gr_cfg.fog_density = 1.45;
            let cin_godrays = crate::raycast::render_camera_png_ex(
                &scene,
                &crate::raycast::CameraView::new(
                    [-14.0, 67.2, -12.0],
                    [3.0, 69.5, 4.0],
                    54.0,
                    [1280, 720],
                    400.0,
                    "sunset",
                    None,
                ),
                &gr_cfg,
                None,
            );
            fs::write(vdir.join("06_cinematic_godrays.png"), &cin_godrays).unwrap();
            // F) Pro Max Night HDR Bloom (0.85) + Cinema Corner Watermark Pill!
            let wm_req = StudioRenderRequest {
                mode: "poster".into(),
                quality: "cinematic".into(),
                width: Some(1280),
                height: Some(720),
                ssaa: Some(2),
                time_of_day: "night".into(),
                cam: Some(cam_hero),
                look_at: Some(look_hero),
                bloom_strength: 0.85,
                watermark: true,
                name: Some("Lantern_Courtyard".into()),
                ..Default::default()
            };
            let wm_res = execute_studio_render(
                scene.clone_for_studio(false),
                &vdir,
                &wm_req,
                "verify-wm",
                None,
            )
            .unwrap();
            let _ = fs::copy(
                &wm_res.path,
                vdir.join("07_promax_hdr_bloom_night_watermark.png"),
            );

            // G) Pro Max Physical Thin-Lens Bokeh DOF (aperture=0.42 focused on pavilion!) + Watermark
            let dof_req = StudioRenderRequest {
                mode: "poster".into(),
                quality: "cinematic".into(),
                width: Some(1280),
                height: Some(720),
                ssaa: Some(2),
                time_of_day: "sunset".into(),
                cam: Some([11.5, 67.8, 12.5]),
                look_at: Some([0.0, 68.5, -2.0]),
                dof_aperture: 0.42,
                bloom_strength: 0.52,
                watermark: true,
                watermark_text: Some("OURANIX PRO | BOKEH DOF + HDR BLOOM · MC 26.3".into()),
                name: Some("Pavilion_Bokeh".into()),
                ..Default::default()
            };
            let dof_res = execute_studio_render(
                scene.clone_for_studio(false),
                &vdir,
                &dof_req,
                "verify-dof",
                None,
            )
            .unwrap();
            let _ = fs::copy(&dof_res.path, vdir.join("08_promax_bokeh_dof_sunset.png"));

            // H) Pro Max Catmull-Rom 4-Keyframe Fly-Through MP4 (3s @ 60fps = 180 frames)!
            let kf_req = StudioRenderRequest {
                mode: "keyframe".into(),
                quality: "cinematic".into(),
                width: Some(1280),
                height: Some(720),
                fps: Some(60),
                duration_sec: Some(3.0),
                ssaa: Some(1),
                time_of_day: "sunset".into(),
                bloom_strength: 0.55,
                watermark: true,
                keyframes: vec![
                    StudioKeyframe {
                        cam: [18.0, 72.0, 22.0],
                        look_at: [0.0, 68.5, -2.0],
                        fov_deg: Some(48.0),
                    },
                    StudioKeyframe {
                        cam: [7.0, 68.0, 12.0],
                        look_at: [0.0, 68.2, -2.0],
                        fov_deg: Some(54.0),
                    },
                    StudioKeyframe {
                        cam: [-9.0, 68.5, 7.0],
                        look_at: [0.0, 69.0, -3.0],
                        fov_deg: Some(52.0),
                    },
                    StudioKeyframe {
                        cam: [-16.0, 76.0, -14.0],
                        look_at: [0.0, 68.0, 0.0],
                        fov_deg: Some(46.0),
                    },
                ],
                name: Some("Pavilion_Keyframe".into()),
                ..Default::default()
            };
            let kf_res = execute_studio_render(
                scene.clone_for_studio(false),
                &vdir,
                &kf_req,
                "verify-kf",
                None,
            )
            .unwrap();
            eprintln!("VERIFY STUDIO KEYFRAME MP4: {:?}", kf_res);

            // I) Dynamic Weather 1: Rainy Night (sky-exposed wet stone puddle reflections + rain streaks + warm lantern bloom)
            let rain_req = StudioRenderRequest {
                mode: "poster".into(),
                quality: "cinematic".into(),
                width: Some(1280),
                height: Some(720),
                ssaa: Some(2),
                time_of_day: "night".into(),
                cam: Some(cam_hero),
                look_at: Some(look_hero),
                bloom_strength: 0.78,
                weather: "rain".into(),
                weather_intensity: 1.0,
                watermark: true,
                watermark_text: Some("OURANIX PRO | RAIN PUDDLE REFLECTIONS".into()),
                name: Some("Pavilion_Rain".into()),
                ..Default::default()
            };
            let rain_res = execute_studio_render(
                scene.clone_for_studio(false),
                &vdir,
                &rain_req,
                "verify-rain",
                None,
            )
            .unwrap();
            let _ = fs::copy(
                &rain_res.path,
                vdir.join("11_weather_rain_puddles_night.png"),
            );

            // J) Dynamic Weather 2: Snowy Twilight (sky-exposed frost dusting + drifting bokeh snowflakes)
            let snow_req = StudioRenderRequest {
                mode: "poster".into(),
                quality: "cinematic".into(),
                width: Some(1280),
                height: Some(720),
                ssaa: Some(2),
                time_of_day: "twilight".into(),
                cam: Some(cam_hero),
                look_at: Some(look_hero),
                bloom_strength: 0.62,
                weather: "snow".into(),
                weather_intensity: 1.0,
                watermark: true,
                watermark_text: Some("OURANIX PRO | WINTER SNOWFALL".into()),
                name: Some("Pavilion_Snow".into()),
                ..Default::default()
            };
            let snow_res = execute_studio_render(
                scene.clone_for_studio(false),
                &vdir,
                &snow_req,
                "verify-snow",
                None,
            )
            .unwrap();
            let _ = fs::copy(&snow_res.path, vdir.join("12_weather_snow_twilight.png"));

            // K) Dynamic Weather 3: Summer Night Fireflies (warm pulsing HDR fireflies pre-Bloom!)
            let ff_req = StudioRenderRequest {
                mode: "poster".into(),
                quality: "cinematic".into(),
                width: Some(1280),
                height: Some(720),
                ssaa: Some(2),
                time_of_day: "night".into(),
                cam: Some(cam_hero),
                look_at: Some(look_hero),
                bloom_strength: 0.88,
                weather: "fireflies".into(),
                weather_intensity: 1.15,
                watermark: true,
                watermark_text: Some("OURANIX PRO | SUMMER NIGHT FIREFLIES".into()),
                name: Some("Pavilion_Fireflies".into()),
                ..Default::default()
            };
            let ff_res = execute_studio_render(
                scene.clone_for_studio(false),
                &vdir,
                &ff_req,
                "verify-fireflies",
                None,
            )
            .unwrap();
            let _ = fs::copy(&ff_res.path, vdir.join("13_weather_fireflies_night.png"));

            // L) 9:16 Vertical Shorts Timelapse (720x1280) with Chinese ASS Phase Subtitles + Real WAV BGM!
            let bgm_wav = vdir.join("verify_bgm.wav");
            write_test_sine_wav(&bgm_wav, 3.0);
            let vert_req = StudioRenderRequest {
                mode: "timelapse".into(),
                quality: "cinematic".into(),
                width: Some(720),
                height: Some(1280),
                fps: Some(24),
                duration_sec: Some(2.5),
                ssaa: Some(1),
                time_of_day: "sweep".into(),
                timelapse_strategy: "history".into(),
                weather: "fireflies".into(),
                weather_intensity: 0.9,
                phase_subtitles: true,
                bgm_path: Some(bgm_wav.to_string_lossy().to_string()),
                bgm_volume: 0.72,
                watermark: true,
                name: Some("Pavilion_Vertical_9x16".into()),
                ..Default::default()
            };
            let vert_res = execute_studio_render(
                scene.clone_for_studio(true),
                &vdir,
                &vert_req,
                "verify-vert",
                None,
            )
            .unwrap();
            eprintln!("VERIFY VERTICAL 9:16 SUBTITLES + BGM MP4: {:?}", vert_res);
            if let Some(ff) = find_ffmpeg() {
                let _ = Command::new(&ff)
                    .args([
                        "-y",
                        "-ss",
                        "1.80",
                        "-i",
                        &vert_res.path,
                        "-frames:v",
                        "1",
                        &vdir
                            .join("14_vertical_9x16_subtitles_frame.png")
                            .to_string_lossy(),
                    ])
                    .status();
            }
        }

        let _ = fs::remove_dir_all(&tmp);
    }

    fn write_test_sine_wav(path: &Path, duration_sec: f32) {
        let sample_rate: u32 = 22050;
        let num_samples = (sample_rate as f32 * duration_sec) as u32;
        let data_bytes = num_samples * 2;
        let mut buf = Vec::with_capacity(44 + data_bytes as usize);
        buf.extend_from_slice(b"RIFF");
        buf.extend_from_slice(&(36 + data_bytes).to_le_bytes());
        buf.extend_from_slice(b"WAVEfmt ");
        buf.extend_from_slice(&16u32.to_le_bytes());
        buf.extend_from_slice(&1u16.to_le_bytes()); // PCM
        buf.extend_from_slice(&1u16.to_le_bytes()); // mono
        buf.extend_from_slice(&sample_rate.to_le_bytes());
        buf.extend_from_slice(&(sample_rate * 2).to_le_bytes());
        buf.extend_from_slice(&2u16.to_le_bytes());
        buf.extend_from_slice(&16u16.to_le_bytes());
        buf.extend_from_slice(b"data");
        buf.extend_from_slice(&data_bytes.to_le_bytes());
        for i in 0..num_samples {
            let t = i as f32 / sample_rate as f32;
            // Gentle C-major ambient pad chord
            let s = (2.0 * std::f32::consts::PI * 261.63 * t).sin() * 0.22
                + (2.0 * std::f32::consts::PI * 329.63 * t).sin() * 0.16
                + (2.0 * std::f32::consts::PI * 392.00 * t).sin() * 0.14;
            let pcm = (s.clamp(-1.0, 1.0) * 18000.0) as i16;
            buf.extend_from_slice(&pcm.to_le_bytes());
        }
        fs::write(path, buf).unwrap();
    }

    #[test]
    fn test_studio_ultimate_weather_vertical_subtitles_and_bgm() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        crate::gpu::init_gpu(&assets, true);
        let tmp = std::env::temp_dir().join("ouranix_test_v012_studio_ultimate");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        let mut w = World::new(&assets);
        w.name = "WeatherShortsDemo".to_string();
        let stone = w.palette.get_or_insert("stone_bricks");
        let wood = w.palette.get_or_insert("spruce_planks");
        let lant = w.palette.get_or_insert("lantern");

        w.begin_tx("01 地基铺设", false);
        for x in -4..=4 {
            for z in -4..=4 {
                w.set_id(x, 64, z, stone);
            }
        }
        w.commit_tx();

        w.begin_tx("02 主体木构与暖灯", false);
        for x in -2..=2 {
            for z in -2..=2 {
                w.set_id(x, 65, z, wood);
            }
        }
        w.set_id(0, 67, 0, lant);
        w.commit_tx();

        // 1) Dynamic weather poster smoke checks (rain + snow + fireflies)
        for weather in ["rain", "snow", "fireflies"] {
            let req = StudioRenderRequest {
                mode: "poster".into(),
                quality: "cinematic".into(),
                width: Some(320),
                height: Some(180),
                ssaa: Some(1),
                time_of_day: "night".into(),
                weather: weather.into(),
                weather_intensity: 1.0,
                ..Default::default()
            };
            let res = execute_studio_render(
                w.clone_for_studio(false),
                &tmp,
                &req,
                &format!("w-{}", weather),
                None,
            )
            .unwrap();
            assert_eq!(res.status, "done");
            assert!(Path::new(&res.path).is_file());
        }

        // 2) 9:16 Vertical Timelapse MP4 with Chinese ASS phase subtitles + real WAV BGM audio muxing!
        let bgm_wav = tmp.join("test_bgm.wav");
        write_test_sine_wav(&bgm_wav, 2.5);
        let req_v = StudioRenderRequest {
            mode: "timelapse".into(),
            quality: "cinematic".into(),
            width: Some(360),
            height: Some(640),
            fps: Some(12),
            duration_sec: Some(2.0),
            ssaa: Some(1),
            time_of_day: "sweep".into(),
            timelapse_strategy: "history".into(),
            weather: "fireflies".into(),
            weather_intensity: 0.85,
            phase_subtitles: true,
            bgm_path: Some(bgm_wav.to_string_lossy().to_string()),
            bgm_volume: 0.75,
            watermark: true,
            ..Default::default()
        };
        let res_v =
            execute_studio_render(w.clone_for_studio(true), &tmp, &req_v, "v012-vert", None)
                .unwrap();
        assert_eq!(res_v.status, "done");
        assert_eq!(res_v.width, 360);
        assert_eq!(res_v.height, 640);
        assert_eq!(res_v.history_steps, 2);
        assert!(Path::new(&res_v.path).is_file());
        assert!(fs::metadata(&res_v.path).unwrap().len() > 4096);

        // If ffprobe is available, verify BOTH 360x640 video AND AAC audio stream exist in the exported MP4!
        if let Ok(out) = Command::new("ffprobe")
            .args([
                "-v",
                "error",
                "-show_entries",
                "stream=codec_type,codec_name,width,height",
                "-of",
                "compact=p=0",
                &res_v.path,
            ])
            .output()
            && out.status.success()
        {
            let txt = String::from_utf8_lossy(&out.stdout);
            assert!(
                txt.contains("codec_type=video")
                    && txt.contains("width=360")
                    && txt.contains("height=640"),
                "Missing 9:16 video stream: {}",
                txt
            );
            assert!(
                txt.contains("codec_type=audio") && txt.contains("codec_name=aac"),
                "Missing muxed AAC BGM audio stream: {}",
                txt
            );
        }

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_studio_pro_max_dof_bloom_watermark_and_keyframes() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        crate::gpu::init_gpu(&assets, true);
        let tmp = std::env::temp_dir().join("ouranix_test_v011_promax");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        let mut w = World::new(&assets);
        w.name = "ProMaxDemo".to_string();
        let stone = w.palette.get_or_insert("stone_bricks");
        let lant = w.palette.get_or_insert("lantern");
        for x in -4..=4 {
            for z in -4..=4 {
                w.set_id(x, 64, z, stone);
            }
        }
        w.set_id(0, 66, 0, lant);
        w.set_id(-3, 66, 3, lant);

        // 1) Catmull-Rom Spline sanity: endpoints match and midpoint interpolates smoothly!
        let kfs = vec![
            StudioKeyframe {
                cam: [12.0, 70.0, 12.0],
                look_at: [0.0, 65.0, 0.0],
                fov_deg: Some(46.0),
            },
            StudioKeyframe {
                cam: [0.0, 68.0, 14.0],
                look_at: [0.0, 65.5, 0.0],
                fov_deg: Some(52.0),
            },
            StudioKeyframe {
                cam: [-12.0, 71.0, 10.0],
                look_at: [0.0, 65.0, 0.0],
                fov_deg: Some(48.0),
            },
        ];
        let sp = KeyframeSpline::build(&kfs, 48.0).unwrap();
        let (c0, _, f0) = sp.sample(0.0);
        let (cm, _, fm) = sp.sample(0.5);
        let (c1, _, f1) = sp.sample(1.0);
        assert!((c0[0] - 12.0).abs() < 0.05 && (c1[0] + 12.0).abs() < 0.05);
        assert!(cm[0].abs() < 2.5 && fm > 48.0 && f0 < 47.0 && f1 > 47.0);

        // 2) Poster with Bokeh DOF + True HDR Bloom + Cinema Watermark Pill
        let req = StudioRenderRequest {
            mode: "poster".into(),
            quality: "cinematic".into(),
            width: Some(480),
            height: Some(270),
            ssaa: Some(1),
            time_of_day: "night".into(),
            cam: Some([10.0, 68.0, 10.0]),
            look_at: Some([0.0, 65.5, 0.0]),
            dof_aperture: 0.35,
            bloom_strength: 0.80,
            watermark: true,
            ..Default::default()
        };
        let poster_res =
            execute_studio_render(w.clone_for_studio(false), &tmp, &req, "pm-poster", None)
                .unwrap();
        assert_eq!(poster_res.status, "done");
        assert!(Path::new(&poster_res.path).is_file());

        // 3) Keyframe Fly-Through MP4 (2s @ 15fps = 30 frames)
        let kf_req = StudioRenderRequest {
            mode: "keyframe".into(),
            quality: "cinematic".into(),
            width: Some(320),
            height: Some(180),
            fps: Some(15),
            duration_sec: Some(2.0),
            ssaa: Some(1),
            time_of_day: "sunset".into(),
            bloom_strength: 0.45,
            watermark: true,
            keyframes: kfs,
            ..Default::default()
        };
        let kf_res =
            execute_studio_render(w.clone_for_studio(false), &tmp, &kf_req, "pm-kf", None).unwrap();
        assert_eq!(kf_res.status, "done");
        assert_eq!(kf_res.mode, "keyframe");
        assert_eq!(kf_res.frame_total, 30);
        assert!(Path::new(&kf_res.path).is_file());

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_v141_letterbox_day_to_night_and_camera_path_exports() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let tmp =
            std::env::temp_dir().join(format!("ouranix_test_v141_cam_path_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        // 1) 2.35:1 cinema letterbox matte bars on 16:9 buffer
        let (w, h) = (320u32, 180u32);
        let mut buf = vec![200u8; (w * h * 4) as usize];
        let bar_h = apply_cinema_letterbox(&mut buf, w, h);
        assert!(
            (18..=30).contains(&bar_h),
            "Expected ~22px letterbox bar on 320x180, got {}",
            bar_h
        );
        // Top-left matte pixel must be dark black matte; center pixel untouched
        assert_eq!(&buf[0..4], &[4, 6, 10, 255]);
        let mid_idx = (((h / 2) * w + (w / 2)) * 4) as usize;
        assert_eq!(&buf[mid_idx..mid_idx + 4], &[200, 200, 200, 200]);

        // 2) Day-to-night continuous sweep progresses monotonically from day sun_y > 0.4 down to night sun_y < -0.18
        let d2n_req = StudioRenderRequest {
            time_of_day: "day_to_night".into(),
            ..Default::default()
        };
        let s0 = build_render_settings(&d2n_req, 1, 0.0, Some(0.0));
        let sm = build_render_settings(&d2n_req, 1, 5.0, Some(0.5));
        let s1 = build_render_settings(&d2n_req, 1, 10.0, Some(1.0));
        assert!(s0.continuous_sky && s1.continuous_sky);
        let y0 = s0.sun_dir_override.unwrap()[1];
        let ym = sm.sun_dir_override.unwrap()[1];
        let y1 = s1.sun_dir_override.unwrap()[1];
        assert!(
            y0 > 0.50 && ym < y0 && y1 < -0.18,
            "day_to_night must descend smoothly: y0={}, ym={}, y1={}",
            y0,
            ym,
            y1
        );

        // 3) Minecraft Java yaw/pitch coordinate convention verification
        let (yaw_s, pitch_h) = cam_look_to_mc_yaw_pitch([0.0, 64.0, 0.0], [0.0, 64.0, 10.0]);
        assert!(
            yaw_s.abs() < 0.01 && pitch_h.abs() < 0.01,
            "+Z should be yaw=0, pitch=0"
        );
        let (yaw_e, _) = cam_look_to_mc_yaw_pitch([0.0, 64.0, 0.0], [10.0, 64.0, 0.0]);
        assert!(
            (yaw_e + 90.0).abs() < 0.01,
            "+X should be yaw=-90, got {}",
            yaw_e
        );
        let (_, pitch_down) = cam_look_to_mc_yaw_pitch([0.0, 74.0, 0.0], [0.0, 64.0, 0.0]);
        assert!(
            (pitch_down - 90.0).abs() < 0.01,
            "-Y should be pitch=+90, got {}",
            pitch_down
        );

        // 4) Export all camera path formats (replaymod, cinedirector, mcfunction, all ZIP) + auto-orbit fallback
        let mut world = World::new(&assets);
        world.name = "CameraPathTest".to_string();
        let stone = world.palette.get_or_insert("stone_bricks");
        for x in -4..=4 {
            for z in -4..=4 {
                world.set_id(x, 64, z, stone);
            }
        }
        let kfs = vec![
            StudioKeyframe {
                cam: [18.0, 76.0, 18.0],
                look_at: [0.0, 66.0, 0.0],
                fov_deg: Some(46.0),
            },
            StudioKeyframe {
                cam: [-18.0, 78.0, 16.0],
                look_at: [0.0, 66.0, 0.0],
                fov_deg: Some(50.0),
            },
            StudioKeyframe {
                cam: [-16.0, 72.0, -18.0],
                look_at: [0.0, 66.0, 0.0],
                fov_deg: Some(48.0),
            },
        ];

        let r_rm = export_camera_path(
            &CameraPathExportRequest {
                keyframes: kfs.clone(),
                duration_sec: 10.0,
                fps: 30,
                format: "replaymod".into(),
                fov_deg: Some(48.0),
                name: Some("SeleneTest".into()),
            },
            Some(&world),
            &tmp,
        )
        .unwrap();
        let rm_txt = fs::read_to_string(&r_rm.path).unwrap();
        assert!(rm_txt.contains("catmull-rom-spline") && rm_txt.contains("camera:position"));

        let r_cd = export_camera_path(
            &CameraPathExportRequest {
                keyframes: kfs.clone(),
                duration_sec: 6.0,
                fps: 20,
                format: "cinedirector".into(),
                fov_deg: Some(48.0),
                name: Some("SeleneTest".into()),
            },
            Some(&world),
            &tmp,
        )
        .unwrap();
        let cd_txt = fs::read_to_string(&r_cd.path).unwrap();
        assert!(cd_txt.contains("ouranix.camera_path.v1") && cd_txt.contains("\"samples\""));

        let r_mcf = export_camera_path(
            &CameraPathExportRequest {
                keyframes: kfs,
                duration_sec: 4.0,
                fps: 20,
                format: "mcfunction".into(),
                fov_deg: Some(48.0),
                name: Some("SeleneTest".into()),
            },
            Some(&world),
            &tmp,
        )
        .unwrap();
        let mcf_txt = fs::read_to_string(&r_mcf.path).unwrap();
        assert!(mcf_txt.contains("ouranix_cam=0") && mcf_txt.contains("run tp @s "));

        // Auto-orbit fallback with empty keyframes -> full ZIP bundle
        let r_all = export_camera_path(
            &CameraPathExportRequest {
                keyframes: Vec::new(),
                duration_sec: 8.0,
                fps: 30,
                format: "all".into(),
                fov_deg: None,
                name: None,
            },
            Some(&world),
            &tmp,
        )
        .unwrap();
        assert!(r_all.filename.ends_with(".zip"));
        assert_eq!(r_all.keyframe_count, 5);
        assert_eq!(r_all.files_included.len(), 4);
        assert!(fs::metadata(&r_all.path).unwrap().len() > 512);

        let _ = fs::remove_dir_all(&tmp);
    }
}
