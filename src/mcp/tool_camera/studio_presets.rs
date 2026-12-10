use super::super::text_ok;
use crate::projects::WorkflowEntry;
use crate::server::AppState;
use base64::Engine;
use serde_json::{Value, json};
use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

pub(super) fn is_studio_preset(preset: &str) -> bool {
    preset.eq_ignore_ascii_case("studio_status")
        || matches!(
            preset.to_ascii_lowercase().as_str(),
            "render_block_states"
                | "preview_blocks"
                | "block_states"
                | "export_camera_path"
                | "camera_path"
                | "export_path"
                | "studio_poster"
                | "studio_orbit"
                | "studio_timelapse"
                | "studio_keyframe"
        )
}

pub(super) async fn handle_studio_preset(
    state: Arc<AppState>,
    wf: Arc<WorkflowEntry>,
    args: &Value,
    preset: &str,
    label: &str,
    bgm_dir: &Path,
) -> Result<Value, String> {
    // 1E-b. Render Studio Async Job Status Poll (`preset='studio_status'`)
    if preset.eq_ignore_ascii_case("studio_status") {
        let job_id_opt = args
            .get("job_id")
            .and_then(|v| v.as_str())
            .map(|s| s.trim())
            .filter(|s| !s.is_empty());
        if let Some(jid) = job_id_opt {
            let found = state.studio_jobs.read().get(jid).cloned();
            return match found {
                Some(job) => Ok(text_ok(json!({
                    "ok": true,
                    "job_id": jid,
                    "job": job
                }))),
                None => Ok(text_ok(json!({
                    "ok": false,
                    "job_id": jid,
                    "error": "Render Studio job not found"
                }))),
            };
        } else {
            let mut jobs: Vec<crate::studio_render::StudioJobStatus> =
                state.studio_jobs.read().values().cloned().collect();
            jobs.sort_by(|a, b| b.job_id.cmp(&a.job_id));
            let caps = crate::studio_render::studio_capabilities();
            return Ok(text_ok(json!({
                "ok": true,
                "capabilities": caps,
                "jobs": jobs
            })));
        }
    }

    // 1E-c. AI Modded & Vanilla Block State Visual Pre-Inspection (`preset='render_block_states' | 'preview_blocks'`)
    if matches!(
        preset.to_ascii_lowercase().as_str(),
        "render_block_states" | "preview_blocks" | "block_states"
    ) {
        let raw_states = args.get("states").and_then(|v| v.as_array()).ok_or(
            "preset='render_block_states' requires non-empty `states` array (1..32 block states)",
        )?;
        if raw_states.is_empty() {
            return Err("`states` must contain 1..32 block states".into());
        }
        let mut parsed_specs: Vec<(String, String)> = Vec::with_capacity(raw_states.len().min(32));
        for item in raw_states.iter().take(32) {
            if let Some(s) = item.as_str() {
                parsed_specs.push((s.to_string(), s.to_string()));
            } else if let Some(obj) = item.as_object() {
                let name = obj
                    .get("name")
                    .or_else(|| obj.get("id"))
                    .or_else(|| obj.get("block"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("minecraft:air")
                    .trim();
                if let Some(props) = obj.get("properties").and_then(|v| v.as_object()) {
                    if props.is_empty() {
                        parsed_specs.push((name.to_string(), name.to_string()));
                    } else {
                        let mut kv: Vec<String> = props
                            .iter()
                            .map(|(k, v)| {
                                let vs = match v {
                                    Value::String(sv) => sv.clone(),
                                    Value::Bool(b) => b.to_string(),
                                    Value::Number(n) => n.to_string(),
                                    other => other.to_string(),
                                };
                                format!("{}={}", k.trim(), vs.trim())
                            })
                            .collect();
                        kv.sort();
                        let full = format!("{}[{}]", name, kv.join(","));
                        parsed_specs.push((full.clone(), full));
                    }
                } else {
                    parsed_specs.push((name.to_string(), name.to_string()));
                }
            } else {
                parsed_specs.push(("minecraft:air".to_string(), "minecraft:air".to_string()));
            }
        }

        let tile_size = args
            .get("tile_size")
            .and_then(|v| v.as_u64())
            .unwrap_or(256)
            .clamp(64, 512) as u32;
        let yaw_deg = args.get("yaw").and_then(|v| v.as_f64()).unwrap_or(45.0) as f32;
        let pitch_deg = args.get("pitch").and_then(|v| v.as_f64()).unwrap_or(32.0) as f32;
        let follow_cam = args
            .get("follow_camera")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let ortho_preview = !args
            .get("projection")
            .and_then(|v| v.as_str())
            .map(|s| s.eq_ignore_ascii_case("perspective") || s.eq_ignore_ascii_case("persp"))
            .unwrap_or(false);
        let cam_dir_override = if follow_cam {
            match (
                args.get("cam").and_then(|v| v.as_array()),
                args.get("look_at").and_then(|v| v.as_array()),
            ) {
                (Some(ca), Some(la)) if ca.len() >= 3 && la.len() >= 3 => Some([
                    (ca[0].as_f64().unwrap_or(1.0) - la[0].as_f64().unwrap_or(0.0)) as f32,
                    (ca[1].as_f64().unwrap_or(1.0) - la[1].as_f64().unwrap_or(0.0)) as f32,
                    (ca[2].as_f64().unwrap_or(1.0) - la[2].as_f64().unwrap_or(0.0)) as f32,
                ]),
                _ => None,
            }
        } else {
            None
        };
        let return_mode = args
            .get("return_mode")
            .and_then(|v| v.as_str())
            .unwrap_or("auto")
            .trim()
            .to_lowercase();

        let items = {
            let w = wf.world.read();
            crate::raycast::render_block_states_preview(
                &w,
                &parsed_specs,
                tile_size,
                yaw_deg,
                pitch_deg,
                cam_dir_override,
                ortho_preview,
            )
        };
        let sheet_png = crate::raycast::compose_block_states_contact_sheet(
            &items,
            yaw_deg,
            pitch_deg,
            ortho_preview,
        );

        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let safe_lbl = label.replace(|c: char| !c.is_alphanumeric() && c != '_', "_");
        let out_dir = state
            .exports_dir
            .join("captures")
            .join(format!("{}_blocks_{}", safe_lbl, ts));
        fs::create_dir_all(&out_dir).map_err(|e| {
            format!(
                "Failed to create block_states capture dir {:?}: {}",
                out_dir, e
            )
        })?;
        let sheet_path = out_dir.join("contact_sheet.png");
        fs::write(&sheet_path, &sheet_png).map_err(|e| {
            format!(
                "Failed to write block_states contact sheet {:?}: {}",
                sheet_path, e
            )
        })?;

        let mut blocks_meta: Vec<Value> = Vec::with_capacity(items.len());
        for it in &items {
            let safe_name: String = it
                .base_name
                .chars()
                .map(|c| {
                    if c.is_alphanumeric() || c == '_' {
                        c
                    } else {
                        '_'
                    }
                })
                .take(40)
                .collect();
            let tile_path = out_dir.join(format!("{:02}_{}.png", it.index, safe_name));
            fs::write(&tile_path, &it.png)
                .map_err(|e| format!("Failed to write block_state tile {:?}: {}", tile_path, e))?;
            blocks_meta.push(json!({
                "index": it.index,
                "input": it.input_label,
                "canonical": it.canonical_spec,
                "base_name": it.base_name,
                "is_air": it.is_air,
                "is_modded": it.is_modded,
                "is_known": it.is_known,
                "missing": !it.is_air && !it.is_known,
                "has_custom_model": it.has_custom_model,
                "box_count": it.box_count,
                "shape": it.shape_name,
                "rgb": it.rgb,
                "transparent": it.transparent,
                "emissive": it.emissive,
                "properties": it.properties,
                "tile_size": it.tile_size,
                "saved_path": tile_path.to_string_lossy(),
            }));
        }

        let mut content: Vec<Value> = Vec::new();
        let eff_mode = match return_mode.as_str() {
            "individual" | "tiles" => "individual",
            "contact_sheet" | "sheet" => "contact_sheet",
            "both" => "both",
            _ => {
                if items.len() == 1 {
                    "individual"
                } else {
                    "contact_sheet"
                }
            }
        };
        if eff_mode == "contact_sheet" || eff_mode == "both" {
            let b64 = base64::engine::general_purpose::STANDARD.encode(&sheet_png);
            content.push(json!({ "type": "image", "data": b64, "mimeType": "image/png" }));
        }
        if eff_mode == "individual" || eff_mode == "both" {
            for it in &items {
                let b64 = base64::engine::general_purpose::STANDARD.encode(&it.png);
                content.push(json!({ "type": "image", "data": b64, "mimeType": "image/png" }));
            }
        }
        let missing_count = items.iter().filter(|it| !it.is_air && !it.is_known).count();
        content.push(json!({
            "type": "text",
            "text": serde_json::to_string_pretty(&json!({
                "ok": true,
                "world_id": wf.id,
                "preset": "render_block_states",
                "return_mode": eff_mode,
                "count": items.len(),
                "missing_count": missing_count,
                "tile_size": tile_size,
                "projection": if ortho_preview { "ortho" } else { "perspective" },
                "yaw": yaw_deg,
                "pitch": pitch_deg,
                "contact_sheet_path": sheet_path.to_string_lossy(),
                "output_dir": out_dir.to_string_lossy(),
                "blocks": blocks_meta
            })).unwrap_or_default()
        }));
        return Ok(json!({ "content": content }));
    }

    // 1E-d. In-Game Camera Path Exporter (`preset='export_camera_path'` -> ReplayMod / CineDirector / Vanilla .mcfunction / ZIP bundle!)
    if matches!(
        preset.to_ascii_lowercase().as_str(),
        "export_camera_path" | "camera_path" | "export_path"
    ) {
        let kfs: Vec<crate::studio_render::StudioKeyframe> = args
            .get("keyframes")
            .and_then(|v| serde_json::from_value(v.clone()).ok())
            .unwrap_or_default();
        let cp_req = crate::studio_render::CameraPathExportRequest {
            keyframes: kfs,
            duration_sec: args
                .get("duration_sec")
                .and_then(|v| v.as_f64())
                .unwrap_or(12.0) as f32,
            fps: args.get("fps").and_then(|v| v.as_u64()).unwrap_or(30) as u32,
            format: args
                .get("format")
                .and_then(|v| v.as_str())
                .unwrap_or("all")
                .to_string(),
            fov_deg: args.get("fov").and_then(|v| v.as_f64()).map(|v| v as f32),
            name: args
                .get("label")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string()),
        };
        let res = {
            let w = wf.world.read();
            crate::studio_render::export_camera_path(&cp_req, Some(&w), &state.exports_dir)?
        };
        return Ok(text_ok(json!({
            "ok": true,
            "world_id": wf.id,
            "camera_path": res
        })));
    }

    // 1F. Pro Cinematic Render Studio (`studio_poster` 4K PNG | `studio_orbit` 60fps MP4 | `studio_timelapse` 60fps Build-Growth MP4 | `studio_keyframe` Catmull-Rom Spline MP4!)
    if matches!(
        preset.to_ascii_lowercase().as_str(),
        "studio_poster" | "studio_orbit" | "studio_timelapse" | "studio_keyframe"
    ) {
        let s_mode = match preset.to_ascii_lowercase().as_str() {
            "studio_orbit" => "orbit",
            "studio_timelapse" => "timelapse",
            "studio_keyframe" => "keyframe",
            _ => "poster",
        };
        let async_job = args
            .get("async_job")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let kfs: Vec<crate::studio_render::StudioKeyframe> = args
            .get("keyframes")
            .and_then(|v| serde_json::from_value(v.clone()).ok())
            .unwrap_or_default();
        let s_req = crate::studio_render::StudioRenderRequest {
            mode: s_mode.to_string(),
            quality: args
                .get("quality")
                .and_then(|v| v.as_str())
                .unwrap_or("cinematic")
                .to_string(),
            width: args.get("width").and_then(|v| v.as_u64()).map(|v| v as u32),
            height: args
                .get("height")
                .and_then(|v| v.as_u64())
                .map(|v| v as u32),
            fps: args.get("fps").and_then(|v| v.as_u64()).map(|v| v as u32),
            duration_sec: args
                .get("duration_sec")
                .and_then(|v| v.as_f64())
                .map(|v| v as f32),
            ssaa: args.get("ssaa").and_then(|v| v.as_u64()).map(|v| v as u32),
            time_of_day: args
                .get("time_of_day")
                .and_then(|v| v.as_str())
                .unwrap_or("sunset")
                .to_string(),
            fov_deg: args.get("fov").and_then(|v| v.as_f64()).unwrap_or(48.0) as f32,
            cam: args.get("cam").and_then(|v| v.as_array()).and_then(|a| {
                if a.len() == 3 {
                    Some([
                        a[0].as_f64()? as f32,
                        a[1].as_f64()? as f32,
                        a[2].as_f64()? as f32,
                    ])
                } else {
                    None
                }
            }),
            look_at: args
                .get("look_at")
                .and_then(|v| v.as_array())
                .and_then(|a| {
                    if a.len() == 3 {
                        Some([
                            a[0].as_f64()? as f32,
                            a[1].as_f64()? as f32,
                            a[2].as_f64()? as f32,
                        ])
                    } else {
                        None
                    }
                }),
            orbit_degrees: args
                .get("orbit_degrees")
                .and_then(|v| v.as_f64())
                .map(|v| v as f32),
            elevation_deg: args
                .get("elevation_deg")
                .and_then(|v| v.as_f64())
                .unwrap_or(26.0) as f32,
            distance_scale: args
                .get("distance_scale")
                .and_then(|v| v.as_f64())
                .unwrap_or(1.0) as f32,
            fog_density: args
                .get("fog_density")
                .and_then(|v| v.as_f64())
                .unwrap_or(1.0) as f32,
            gi_strength: args
                .get("gi_strength")
                .and_then(|v| v.as_f64())
                .unwrap_or(1.0) as f32,
            exposure: args
                .get("exposure")
                .and_then(|v| v.as_f64())
                .unwrap_or(1.08) as f32,
            soft_shadows: args
                .get("soft_shadows")
                .and_then(|v| v.as_bool())
                .unwrap_or(true),
            water_reflections: args
                .get("water_reflections")
                .and_then(|v| v.as_bool())
                .unwrap_or(true),
            dof_aperture: args
                .get("dof_aperture")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0) as f32,
            dof_focus_dist: args
                .get("dof_focus_dist")
                .and_then(|v| v.as_f64())
                .map(|v| v as f32),
            bloom_strength: args
                .get("bloom_strength")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.42) as f32,
            weather: args
                .get("weather")
                .and_then(|v| v.as_str())
                .unwrap_or("clear")
                .to_string(),
            weather_intensity: args
                .get("weather_intensity")
                .and_then(|v| v.as_f64())
                .unwrap_or(1.0) as f32,
            phase_subtitles: args
                .get("phase_subtitles")
                .and_then(|v| v.as_bool())
                .unwrap_or(false),
            bgm_path: match args
                .get("bgm_path")
                .and_then(|v| v.as_str())
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
            {
                Some(raw_bgm) => Some(
                    crate::io_guard::resolve_user_path_for_mode(
                        state.allow_remote,
                        &[bgm_dir],
                        raw_bgm,
                        false,
                        true,
                        "studio bgm_path",
                    )?
                    .to_string_lossy()
                    .to_string(),
                ),
                None => None,
            },
            bgm_volume: args
                .get("bgm_volume")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.72) as f32,
            watermark: args
                .get("watermark")
                .and_then(|v| v.as_bool())
                .unwrap_or(false),
            watermark_text: args
                .get("watermark_text")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string()),
            letterbox: args
                .get("letterbox")
                .and_then(|v| v.as_bool())
                .unwrap_or(false),
            keyframes: kfs,
            timelapse_strategy: args
                .get("timelapse_strategy")
                .and_then(|v| v.as_str())
                .unwrap_or("auto")
                .to_string(),
            name: args
                .get("label")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string()),
        };
        let (scratch, hist_steps) = {
            let w = wf.world.read();
            (
                w.clone_for_studio(s_mode == "timelapse"),
                w.undo_stack.len(),
            )
        };
        let exp_dir = state.exports_dir.clone();
        let ts_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        let jid = format!("mcp-studio-{}", ts_ms);
        let init_status = crate::studio_render::StudioJobStatus {
            job_id: jid.clone(),
            mode: s_req.mode.clone(),
            quality: s_req.quality.clone(),
            status: "running".to_string(),
            progress: 0.01,
            frame_cur: 0,
            frame_total: 1,
            stage: "正在初始化电影级 GPU 渲染工坊...".to_string(),
            encoder: "initializing".to_string(),
            filename: String::new(),
            path: String::new(),
            download_url: String::new(),
            width: s_req.width.unwrap_or(1920),
            height: s_req.height.unwrap_or(1080),
            fps: s_req.fps.unwrap_or(60),
            duration_sec: s_req.duration_sec.unwrap_or(8.0),
            size_mb: 0.0,
            elapsed_sec: 0.0,
            history_steps: hist_steps,
            timelapse_strategy: s_req.timelapse_strategy.clone(),
            gpu_renderer: crate::gpu::gpu_status().adapter_name,
            error: None,
        };
        {
            let mut map = state.studio_jobs.write();
            if map.len() > 24
                && let Some(oldest) = map.keys().next().cloned()
            {
                map.remove(&oldest);
            }
            map.insert(jid.clone(), init_status.clone());
        }
        let jobs_arc = state.studio_jobs.clone();

        if async_job {
            let jid_bg = jid.clone();
            tokio::task::spawn_blocking(move || {
                if let Err(err) = crate::studio_render::execute_studio_render(
                    scratch,
                    &exp_dir,
                    &s_req,
                    &jid_bg,
                    Some(jobs_arc.clone()),
                ) {
                    let mut map = jobs_arc.write();
                    if let Some(s) = map.get_mut(&jid_bg) {
                        s.status = "error".to_string();
                        s.stage = "渲染失败".to_string();
                        s.error = Some(err);
                    }
                }
            });
            return Ok(text_ok(json!({
                "ok": true,
                "async": true,
                "world_id": wf.id,
                "job_id": jid,
                "job": init_status,
                "next_step": "Poll ouranix_capture_camera(preset='studio_status', job_id=...) until job.status == 'done' (or 'error')."
            })));
        }

        let jid_sync = jid.clone();
        let job_res =
            tokio::task::spawn_blocking(move || match crate::studio_render::execute_studio_render(
                scratch,
                &exp_dir,
                &s_req,
                &jid_sync,
                Some(jobs_arc.clone()),
            ) {
                Ok(res) => Ok(res),
                Err(err) => {
                    let mut map = jobs_arc.write();
                    if let Some(s) = map.get_mut(&jid_sync) {
                        s.status = "error".to_string();
                        s.stage = "渲染失败".to_string();
                        s.error = Some(err.clone());
                    }
                    Err(err)
                }
            })
            .await
            .map_err(|e| format!("Studio render worker error: {}", e))??;

        let mut content: Vec<Value> = Vec::new();
        // For PNG poster <= 6 MB, also attach a compact visual preview for the AI!
        if s_mode == "poster"
            && let Ok(raw_png) = fs::read(&job_res.path)
            && let Ok(im) = crate::io_guard::decode_image_standard(&raw_png)
        {
            let thumb = im.thumbnail(1280, 720);
            let mut tbuf = std::io::Cursor::new(Vec::new());
            if thumb.write_to(&mut tbuf, image::ImageFormat::Png).is_ok() {
                let b64 = base64::engine::general_purpose::STANDARD.encode(tbuf.into_inner());
                content.push(json!({ "type": "image", "data": b64, "mimeType": "image/png" }));
            }
        }
        content.push(json!({
            "type": "text",
            "text": serde_json::to_string_pretty(&json!({
                "ok": true,
                "world_id": wf.id,
                "job_id": jid,
                "studio": job_res
            })).unwrap_or_default()
        }));
        return Ok(json!({ "content": content }));
    }

    Err(format!("Unsupported studio preset: {preset}"))
}
