use super::{
    KeyframeSpline, StudioKeyframe, compute_auto_framing, orbit_camera_pos, sanitize_stem,
};
use crate::world::World;
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::Write;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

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
