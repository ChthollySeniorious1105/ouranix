use crate::gpu::{RenderSettings, gpu_status};
use crate::raycast::render_camera_rgba_ex;
use crate::world::World;
use image::{ImageBuffer, Rgba};
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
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

mod camera_path;
mod overlay;
mod timeline;
pub use camera_path::*;
use overlay::*;
pub use overlay::{apply_cinema_letterbox, stamp_cinema_watermark};
use timeline::*;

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

#[cfg(test)]
mod tests;
