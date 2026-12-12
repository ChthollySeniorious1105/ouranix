use crate::server::AppState;
use base64::Engine;
use serde_json::{Value, json};
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ImageReturnMode {
    Paths,
    Inline,
    None,
}

impl ImageReturnMode {
    fn as_str(self) -> &'static str {
        match self {
            Self::Paths => "paths",
            Self::Inline => "inline",
            Self::None => "none",
        }
    }
}

fn parse_image_return_mode(
    args: &Value,
    default_mode: ImageReturnMode,
) -> Result<ImageReturnMode, String> {
    let Some(raw) = args.get("images").and_then(|v| v.as_str()) else {
        return Ok(default_mode);
    };
    match raw.trim().to_ascii_lowercase().as_str() {
        "" => Ok(default_mode),
        "paths" | "path" | "file" | "files" => Ok(ImageReturnMode::Paths),
        "inline" | "base64" | "embed" => Ok(ImageReturnMode::Inline),
        "none" | "off" | "json" | "json_only" => Ok(ImageReturnMode::None),
        other => Err(format!(
            "Invalid `images` mode '{}': expected 'paths' | 'inline' | 'none'",
            other
        )),
    }
}

/// Write camera/analysis images to disk (unless `images='none'`), attach structured file paths to JSON,
/// and only inline base64 MCP image blocks when `images='inline'` is requested.
pub(super) fn pack_camera_images_response(
    mode: ImageReturnMode,
    entries: Vec<(String, PathBuf, Vec<u8>)>,
    mut meta: Value,
) -> Value {
    let mut image_records: Vec<Value> = Vec::new();
    let mut saved_paths: Vec<String> = Vec::new();
    let mut content: Vec<Value> = Vec::new();

    if mode != ImageReturnMode::None {
        for (tag, fpath, png_bytes) in entries {
            let _ = fs::write(&fpath, &png_bytes);
            let path_str = fpath.to_string_lossy().to_string();
            let byte_len = png_bytes.len();
            image_records.push(json!({
                "tag": tag,
                "path": path_str,
                "bytes": byte_len,
            }));
            saved_paths.push(path_str);
            if mode == ImageReturnMode::Inline {
                let b64 = base64::engine::general_purpose::STANDARD.encode(&png_bytes);
                content.push(json!({
                    "type": "image",
                    "data": b64,
                    "mimeType": "image/png"
                }));
            }
        }
    }

    meta["images_mode"] = json!(mode.as_str());
    meta["images"] = json!(image_records);
    if !saved_paths.is_empty() {
        meta["saved_paths"] = json!(saved_paths);
        if meta.get("saved_path").is_none() {
            meta["saved_path"] = json!(saved_paths[0]);
        }
    } else if mode == ImageReturnMode::None {
        meta["saved_paths"] = json!([]);
    }
    content.push(json!({
        "type": "text",
        "text": serde_json::to_string_pretty(&meta).unwrap_or_default()
    }));
    json!({ "content": content })
}

mod inspect_presets;
mod studio_presets;
mod vision_presets;

pub(super) type ParsedViewsWithFlags = (
    Vec<crate::vision::MultiViewInput>,
    Vec<(Option<String>, Option<String>)>,
);

pub(super) fn resolve_ref_file(
    state: &AppState,
    lib_dir: &std::path::Path,
    raw: &str,
    lbl: &str,
) -> Result<PathBuf, String> {
    crate::io_guard::resolve_user_path_for_mode(
        state.allow_remote,
        &[&state.exports_dir, &state.workflows.projects_dir, lib_dir],
        raw,
        false,
        true,
        lbl,
    )
}

pub(super) fn parse_views_list_ex(
    state: &AppState,
    lib_dir: &std::path::Path,
    args: &Value,
    default_view: &str,
) -> Result<ParsedViewsWithFlags, String> {
    let Some(arr) = args.get("views").and_then(|v| v.as_array()) else {
        return Ok((Vec::new(), Vec::new()));
    };
    let mut out = Vec::with_capacity(arr.len());
    let mut flags = Vec::with_capacity(arr.len());
    for (i, item) in arr.iter().enumerate() {
        let Some(p) = item
            .get("ref")
            .or_else(|| item.get("path"))
            .or_else(|| item.get("reference_image"))
            .and_then(|v| v.as_str())
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        let resolved_p = resolve_ref_file(state, lib_dir, p, "multiview reference image")?;
        let vn = item
            .get("view")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(default_view)
            .to_string();
        let lbl = item
            .get("label")
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| format!("V{}", i + 1));
        let pv_pose = item
            .get("pose")
            .or_else(|| item.get("camera_pose"))
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_string());
        let pv_proj = item
            .get("projection")
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_string());
        out.push(crate::vision::MultiViewInput {
            view: vn,
            path: resolved_p.to_string_lossy().to_string(),
            label: lbl,
        });
        flags.push((pv_pose, pv_proj));
    }
    Ok((out, flags))
}

pub(super) fn parse_views_list(
    state: &AppState,
    lib_dir: &std::path::Path,
    args: &Value,
) -> Result<Vec<crate::vision::MultiViewInput>, String> {
    Ok(parse_views_list_ex(state, lib_dir, args, "front")?.0)
}

pub(super) fn parse_user_bounds(args: &Value) -> Option<[i32; 6]> {
    args.get("bounds").and_then(|v| v.as_array()).and_then(|a| {
        if a.len() == 6 {
            Some([
                a[0].as_i64().unwrap_or(0) as i32,
                a[1].as_i64().unwrap_or(64) as i32,
                a[2].as_i64().unwrap_or(0) as i32,
                a[3].as_i64().unwrap_or(16) as i32,
                a[4].as_i64().unwrap_or(80) as i32,
                a[5].as_i64().unwrap_or(16) as i32,
            ])
        } else {
            None
        }
    })
}

pub(super) async fn handle_capture_camera(
    state: Arc<AppState>,
    args: &Value,
    arg_world: Option<&str>,
) -> Result<Value, String> {
    let wf = state.workflows.get_or_create(arg_world, None);
    let fov = args.get("fov").and_then(|v| v.as_f64()).unwrap_or(54.0) as f32;
    let width = args.get("width").and_then(|v| v.as_u64()).unwrap_or(960) as u32;
    let height = args.get("height").and_then(|v| v.as_u64()).unwrap_or(540) as u32;
    let user_max_dist = args
        .get("max_dist")
        .and_then(|v| v.as_f64())
        .map(|v| v as f32);
    let req_quality_top = args
        .get("quality")
        .and_then(|v| v.as_str())
        .unwrap_or("standard");
    let time_of_day = args
        .get("time_of_day")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(if req_quality_top.eq_ignore_ascii_case("cinematic") {
            "sunset"
        } else {
            "day"
        });
    let clip_y = args
        .get("clip_y")
        .and_then(|v| v.as_i64())
        .map(|v| v as i32);
    let label = args
        .get("label")
        .and_then(|v| v.as_str())
        .unwrap_or("capture");
    let preset = args.get("preset").and_then(|v| v.as_str()).unwrap_or("");
    let explicit_projection_arg = args
        .get("projection")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let projection = explicit_projection_arg.unwrap_or("perspective");
    let is_ref_analysis_preset = preset.eq_ignore_ascii_case("analyze_ref")
        || preset.eq_ignore_ascii_case("analyze_multiview")
        || preset.eq_ignore_ascii_case("visual_hull")
        || preset.eq_ignore_ascii_case("multiview_diff")
        || (preset.is_empty()
            && args
                .get("reference_image")
                .and_then(|v| v.as_str())
                .map(|s| !s.trim().is_empty())
                .unwrap_or(false));
    let images_mode = parse_image_return_mode(
        args,
        if is_ref_analysis_preset {
            ImageReturnMode::Paths
        } else {
            ImageReturnMode::Inline
        },
    )?;
    let is_ortho_req =
        projection.eq_ignore_ascii_case("ortho") || projection.eq_ignore_ascii_case("orthographic");
    let ortho_scale_opt = args
        .get("ortho_scale")
        .and_then(|v| v.as_f64())
        .map(|v| v as f32);
    let front_axis = args
        .get("front_axis")
        .and_then(|v| v.as_str())
        .unwrap_or("+z");
    let diff_mode = args
        .get("diff_mode")
        .and_then(|v| v.as_str())
        .unwrap_or("side_by_side");
    let dm_lo = diff_mode.to_ascii_lowercase();
    let edge_overlay =
        dm_lo == "edge_overlay" || dm_lo == "edges" || dm_lo == "semantic_edges" || dm_lo == "all";
    let semantic_overlay =
        dm_lo == "semantic" || dm_lo == "heatmap" || dm_lo == "semantic_edges" || dm_lo == "all";
    let auto_match_camera = args
        .get("auto_match_camera")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let overlay_axes = args
        .get("overlay_axes")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let overlay_grid = args
        .get("overlay_grid")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let lib_dir = state.library.read().library_dir.clone();
    let bgm_dir = state.exports_dir.join("_bgm");
    let resolve_ref_file = |raw: &str, lbl: &str| resolve_ref_file(&state, &lib_dir, raw, lbl);
    let compare_image = match args
        .get("compare_image")
        .and_then(|v| v.as_str())
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
    {
        Some(raw) => Some(resolve_ref_file(raw, "compare_image")?),
        None => None,
    };

    let parse_user_bounds = || parse_user_bounds(args);

    // 0. Opt-in Pure-Text ASCII 3D Views (`preset="ascii_views"` | `"text_views"` | `"ascii_blueprint"`):
    //    4 orthographic facades + relief depth maps + top heightmap + key XZ floor slices (zero image tokens!).
    if preset.eq_ignore_ascii_case("ascii_views")
        || preset.eq_ignore_ascii_case("text_views")
        || preset.eq_ignore_ascii_case("ascii_blueprint")
    {
        let mut rep = {
            let mut w = wf.world.write();
            crate::text_vision::render_ascii_views(&mut w, args)?
        };
        rep["world_id"] = json!(wf.id);
        let rendered_text = rep
            .get("rendered_text")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let mut content = vec![json!({ "type": "text", "text": rendered_text })];
        if let Some(audit) = rep.get("text_audit").filter(|v| !v.is_null()) {
            content.push(json!({
                "type": "text",
                "text": serde_json::to_string_pretty(audit).unwrap_or_default()
            }));
        }
        return Ok(json!({ "content": content }));
    }

    if inspect_presets::is_inspect_preset(preset) {
        return inspect_presets::handle_inspect_preset(inspect_presets::InspectPresetCtx {
            state,
            wf,
            args,
            preset,
            label,
            width,
            height,
            fov,
            time_of_day,
            clip_y,
            front_axis,
            is_ortho_req,
            ortho_scale_opt,
            images_mode,
            lib_dir: &lib_dir,
        })
        .await;
    }

    if is_ref_analysis_preset {
        return vision_presets::handle_vision_preset(vision_presets::VisionPresetCtx {
            state,
            wf,
            args,
            preset,
            label,
            width,
            height,
            fov,
            time_of_day,
            clip_y,
            images_mode,
            explicit_projection_arg,
            is_ortho_req,
            ortho_scale_opt,
            front_axis,
            edge_overlay,
            semantic_overlay,
            auto_match_camera,
            overlay_axes,
            overlay_grid,
            compare_image,
            lib_dir: &lib_dir,
        })
        .await;
    }

    // 1E. Automatic Interior Room Photography (Multi-room board or single-room 360° N/E/S/W) & Terrain-Stripped Underside View
    if preset.eq_ignore_ascii_case("interior_rooms") || preset.eq_ignore_ascii_case("underside") {
        let user_bounds = parse_user_bounds();
        let is_underside = preset.eq_ignore_ascii_case("underside");
        let room_index = args
            .get("room_index")
            .and_then(|v| v.as_u64())
            .map(|v| v as usize);
        let max_rooms = args.get("max_rooms").and_then(|v| v.as_u64()).unwrap_or(4) as usize;
        let strip_bottom_layers = args
            .get("strip_bottom_layers")
            .and_then(|v| v.as_i64())
            .unwrap_or(1) as i32;
        let walk_start = args
            .get("walk_start")
            .and_then(|v| v.as_array())
            .and_then(|a| {
                if a.len() == 3 {
                    Some([
                        a[0].as_i64()? as i32,
                        a[1].as_i64()? as i32,
                        a[2].as_i64()? as i32,
                    ])
                } else {
                    None
                }
            });
        let explicit_tod = args
            .get("time_of_day")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let (final_png, mut meta) = {
            let w = wf.world.read();
            let b = user_bounds
                .or_else(|| w.occupied_bounds())
                .unwrap_or([-12, 64, -12, 12, 80, 12]);
            if is_underside {
                crate::interior::render_underside_png(
                    &w,
                    b,
                    strip_bottom_layers,
                    width,
                    height,
                    time_of_day,
                    overlay_grid,
                )?
            } else {
                crate::interior::render_interior_rooms_png(
                    &w,
                    b,
                    &crate::interior::InteriorRenderOpts {
                        room_index,
                        max_rooms,
                        width,
                        height,
                        time_of_day: explicit_tod,
                        walk_start,
                    },
                )?
            }
        };
        let cap_dir = state.exports_dir.join("captures");
        let _ = fs::create_dir_all(&cap_dir);
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let kind_tag = if is_underside {
            "underside"
        } else {
            "interior_rooms"
        };
        let fname = format!(
            "{}_{}_{}.png",
            label.replace(|c: char| !c.is_alphanumeric() && c != '_', "_"),
            kind_tag,
            ts
        );
        let fpath = cap_dir.join(&fname);
        let _ = fs::write(&fpath, &final_png);
        let b64 = base64::engine::general_purpose::STANDARD.encode(&final_png);
        meta["world_id"] = json!(wf.id);
        meta["saved_path"] = json!(fpath.to_string_lossy());
        return Ok(json!({
            "content": [
                { "type": "image", "data": b64, "mimeType": "image/png" },
                { "type": "text", "text": serde_json::to_string_pretty(&meta).unwrap_or_default() }
            ]
        }));
    }

    // 2. 2x2 Turnaround, 2x2 Tight Closeups, 2x2 Multi-Scale (Macro+Top+Meso+Micro), or 2x2 True Orthographic Elevations Contact Sheets
    if preset.eq_ignore_ascii_case("turnaround")
        || preset.eq_ignore_ascii_case("closeups")
        || preset.eq_ignore_ascii_case("ortho_elevations")
        || preset.eq_ignore_ascii_case("multiscale")
    {
        let user_bounds = parse_user_bounds();
        let is_closeups = preset.eq_ignore_ascii_case("closeups");
        let is_ortho_sheet = preset.eq_ignore_ascii_case("ortho_elevations");
        let is_multiscale = preset.eq_ignore_ascii_case("multiscale");
        let req_quality = args
            .get("quality")
            .and_then(|v| v.as_str())
            .unwrap_or("standard");
        let (final_png, mut meta) = {
            let w = wf.world.read();
            let b = user_bounds
                .or_else(|| w.occupied_bounds())
                .unwrap_or([-8, 64, -8, 8, 76, 8]);
            let (png_bytes, mut m) = if is_multiscale {
                crate::raycast::try_render_multiscale_png(
                    &w,
                    b,
                    fov,
                    width,
                    height,
                    time_of_day,
                    req_quality,
                )?
            } else if is_ortho_sheet {
                crate::raycast::try_render_ortho_elevations_png(
                    &w,
                    b,
                    &crate::raycast::OrthoElevationOpts {
                        front_axis,
                        width,
                        height,
                        time_of_day,
                        overlay_grid,
                        overlay_axes,
                    },
                )?
            } else if is_closeups {
                crate::raycast::try_render_closeups_png(
                    &w,
                    b,
                    width,
                    height,
                    time_of_day,
                    overlay_axes,
                    overlay_grid,
                )?
            } else {
                crate::raycast::try_render_turnaround_png(
                    &w,
                    b,
                    fov,
                    width,
                    height,
                    time_of_day,
                    clip_y,
                )?
            };
            if let Some(ref cmp_p) = compare_image {
                let (dp, dm) = crate::vision::compose_side_by_side_diff_with_metrics_ex(
                    None,
                    &w.palette,
                    cmp_p,
                    &png_bytes,
                    overlay_grid,
                    edge_overlay,
                    semantic_overlay,
                )?;
                m["side_by_side_diff"] = json!(true);
                m["edge_overlay"] = json!(edge_overlay);
                m["semantic_overlay"] = json!(semantic_overlay);
                m["diff_metrics"] = dm;
                (dp, m)
            } else {
                (png_bytes, m)
            }
        };
        let cap_dir = state.exports_dir.join("captures");
        let _ = fs::create_dir_all(&cap_dir);
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let kind_tag = if is_multiscale {
            "multiscale"
        } else if is_ortho_sheet {
            "ortho"
        } else if is_closeups {
            "closeups"
        } else {
            "turnaround"
        };
        let fname = format!(
            "{}_{}_{}.png",
            label.replace(|c: char| !c.is_alphanumeric() && c != '_', "_"),
            kind_tag,
            ts
        );
        let fpath = cap_dir.join(&fname);
        let _ = fs::write(&fpath, &final_png);
        let b64 = base64::engine::general_purpose::STANDARD.encode(&final_png);
        meta["world_id"] = json!(wf.id);
        meta["saved_path"] = json!(fpath.to_string_lossy());
        return Ok(json!({
            "content": [
                { "type": "image", "data": b64, "mimeType": "image/png" },
                { "type": "text", "text": serde_json::to_string_pretty(&meta).unwrap_or_default() }
            ]
        }));
    }

    if studio_presets::is_studio_preset(preset) {
        return studio_presets::handle_studio_preset(state, wf, args, preset, label, &bgm_dir)
            .await;
    }

    // 3. Standard, Authentic Minecraft Vanilla, OR Cinematic Single-Angle Raycast Camera!
    let quality_s = args
        .get("quality")
        .and_then(|v| v.as_str())
        .unwrap_or("standard")
        .trim()
        .to_lowercase();
    let is_vanilla_req = matches!(quality_s.as_str(), "vanilla" | "mc_vanilla" | "classic");
    let is_cinematic_req = quality_s == "cinematic";
    let is_transparent_req = args
        .get("transparent")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let anim_time_opt = args
        .get("anim_time")
        .and_then(|v| v.as_f64())
        .map(|v| v as f32);
    let mut render_cfg = if is_vanilla_req {
        crate::gpu::RenderSettings::vanilla()
    } else if is_cinematic_req {
        let mut c = crate::gpu::RenderSettings::cinematic();
        if let Some(s) = args.get("ssaa").and_then(|v| v.as_u64()) {
            c.ssaa = (s as u32).clamp(1, 2);
        }
        if let Some(f) = args.get("fog_density").and_then(|v| v.as_f64()) {
            c.fog_density = (f as f32).clamp(0.0, 2.5);
        }
        if let Some(g) = args.get("gi_strength").and_then(|v| v.as_f64()) {
            c.gi_strength = (g as f32).clamp(0.0, 2.0);
        }
        if let Some(e) = args.get("exposure").and_then(|v| v.as_f64()) {
            c.exposure = (e as f32).clamp(0.5, 2.0);
        }
        if let Some(ss) = args.get("soft_shadows").and_then(|v| v.as_bool()) {
            c.sun_softness = if ss { 0.044 } else { 0.0 };
        }
        if let Some(wr) = args.get("water_reflections").and_then(|v| v.as_bool()) {
            c.water_reflections = wr;
        }
        if let Some(da) = args.get("dof_aperture").and_then(|v| v.as_f64()) {
            c.dof_aperture = (da as f32).clamp(0.0, 1.2);
        }
        if let Some(df) = args.get("dof_focus_dist").and_then(|v| v.as_f64()) {
            c.dof_focus_dist = (df as f32).max(0.0);
        }
        if let Some(bs) = args.get("bloom_strength").and_then(|v| v.as_f64()) {
            c.bloom_strength = (bs as f32).clamp(0.0, 2.0);
        }
        if let Some(wt) = args.get("weather").and_then(|v| v.as_str()) {
            c.weather = wt.to_string();
        }
        if let Some(wi) = args.get("weather_intensity").and_then(|v| v.as_f64()) {
            c.weather_intensity = (wi as f32).clamp(0.0, 1.8);
        }
        c
    } else {
        crate::gpu::RenderSettings::standard()
    };
    render_cfg.transparent_bg = is_transparent_req;
    let include_audit_req = args
        .get("include_audit")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let (
        cam,
        look_at,
        used_max_dist,
        occ_bounds,
        final_png,
        diff_metrics_opt,
        used_renderer,
        snap_rev,
        snap_uid,
        snap_parts_count,
        audit_opt,
    ) = {
        let w = wf.world.read();
        let snap_rev = w.revision;
        let snap_uid = w.uid;
        let snap_parts_count = w.parts.len();
        let bounds_opt = w.info().bounds;
        let occ_b = parse_user_bounds().or_else(|| w.occupied_bounds());
        let max_w = if is_cinematic_req || is_vanilla_req {
            3840
        } else {
            1920
        };
        let max_h = if is_cinematic_req || is_vanilla_req {
            2160
        } else {
            1080
        };
        let aspect = width.clamp(160, max_w) as f32 / height.clamp(120, max_h) as f32;

        let yaw_opt = args.get("yaw").and_then(|v| v.as_f64()).map(|v| v as f32);
        let pitch_opt = args.get("pitch").and_then(|v| v.as_f64()).map(|v| v as f32);
        let dist_opt = args
            .get("distance")
            .or_else(|| args.get("dist"))
            .and_then(|v| v.as_f64())
            .map(|v| v as f32);
        let explicit_look_at_opt = args
            .get("look_at")
            .and_then(|v| v.as_array())
            .filter(|a| a.len() >= 3)
            .map(|la| {
                [
                    la[0].as_f64().unwrap_or(0.0) as f32,
                    la[1].as_f64().unwrap_or(70.0) as f32,
                    la[2].as_f64().unwrap_or(0.0) as f32,
                ]
            });

        let (mut c, l, mut eff_fov, auto_md) = if let (Some(ca), Some(l0)) = (
            args.get("cam")
                .and_then(|v| v.as_array())
                .filter(|a| a.len() >= 3),
            explicit_look_at_opt,
        ) {
            let c0 = [
                ca[0].as_f64().unwrap_or(0.0) as f32,
                ca[1].as_f64().unwrap_or(100.0) as f32,
                ca[2].as_f64().unwrap_or(80.0) as f32,
            ];
            let f0 = if is_ortho_req {
                let span_est = occ_b
                    .map(|bb| {
                        ((bb[3] - bb[0]).max(bb[4] - bb[1]).max(bb[5] - bb[2]) as f32).max(8.0)
                    })
                    .unwrap_or(24.0);
                -ortho_scale_opt.unwrap_or(span_est * 0.65)
            } else {
                fov
            };
            (c0, l0, f0, 0.0f32)
        } else if matches!(
            preset.to_ascii_lowercase().as_str(),
            "front"
                | "back"
                | "left"
                | "right"
                | "front_left"
                | "front_right"
                | "back_left"
                | "back_right"
        ) {
            let bb = occ_b.unwrap_or([-12, 64, -12, 12, 80, 12]);
            let (c0, l0, mut f0, md0) = crate::raycast::camera_for_named_view(
                bb,
                preset,
                front_axis,
                is_ortho_req,
                fov,
                aspect,
            );
            if is_ortho_req && let Some(os) = ortho_scale_opt {
                f0 = -os.abs();
            }
            (c0, l0, f0, md0)
        } else if let Some(ref b) = bounds_opt {
            let cx = (b.min_x + b.max_x) as f32 * 0.5;
            let top_y = clip_y.map_or(b.max_y, |cy| b.max_y.min(cy));
            let cy = (b.min_y + top_y) as f32 * 0.45;
            let cz = (b.min_z + b.max_z) as f32 * 0.5;
            let span = ((b.max_x - b.min_x)
                .max(b.max_z - b.min_z)
                .max(top_y - b.min_y) as f32)
                .max(24.0);
            let target = explicit_look_at_opt.unwrap_or([cx, cy, cz]);
            let (c0, l0) = if yaw_opt.is_some() || pitch_opt.is_some() || dist_opt.is_some() {
                let yaw_rad = yaw_opt.unwrap_or(45.0).to_radians();
                let pitch_rad = pitch_opt.unwrap_or(24.5).clamp(-85.0, 85.0).to_radians();
                let orbit_r = dist_opt.unwrap_or(span * 1.32).max(4.0);
                let cp = pitch_rad.cos();
                (
                    [
                        target[0] + orbit_r * cp * yaw_rad.sin(),
                        target[1] + orbit_r * pitch_rad.sin(),
                        target[2] + orbit_r * cp * yaw_rad.cos(),
                    ],
                    target,
                )
            } else {
                match preset {
                    "top" => (
                        [target[0] + 0.5, top_y as f32 + span * 1.15, target[2] + 0.5],
                        target,
                    ),
                    "auto_opposite" => (
                        [
                            target[0] - span * 0.85,
                            target[1] + span * 0.55,
                            target[2] - span * 0.85,
                        ],
                        target,
                    ),
                    _ => (
                        [
                            target[0] + span * 0.85,
                            target[1] + span * 0.55,
                            target[2] + span * 0.85,
                        ],
                        target,
                    ),
                }
            };
            let f0 = if is_ortho_req {
                -ortho_scale_opt.unwrap_or(span * 0.65)
            } else {
                fov
            };
            (c0, l0, f0, 0.0f32)
        } else {
            let target = explicit_look_at_opt.unwrap_or([0.0, 64.0, 0.0]);
            let c0 = if yaw_opt.is_some() || pitch_opt.is_some() || dist_opt.is_some() {
                let yaw_rad = yaw_opt.unwrap_or(45.0).to_radians();
                let pitch_rad = pitch_opt.unwrap_or(20.0).clamp(-85.0, 85.0).to_radians();
                let orbit_r = dist_opt.unwrap_or(90.0).max(4.0);
                let cp = pitch_rad.cos();
                [
                    target[0] + orbit_r * cp * yaw_rad.sin(),
                    target[1] + orbit_r * pitch_rad.sin(),
                    target[2] + orbit_r * cp * yaw_rad.cos(),
                ]
            } else {
                [60.0, 95.0, 60.0]
            };
            (
                c0,
                target,
                if is_ortho_req {
                    -ortho_scale_opt.unwrap_or(20.0)
                } else {
                    fov
                },
                0.0f32,
            )
        };

        let max_dist = if let Some(md) = user_max_dist {
            md.clamp(64.0, 16000.0)
        } else if auto_md > 0.0 {
            auto_md
        } else if let Some(ref b) = bounds_opt {
            let dx = (c[0] - b.min_x as f32)
                .abs()
                .max((c[0] - b.max_x as f32).abs());
            let dy = (c[1] - b.min_y as f32)
                .abs()
                .max((c[1] - b.max_y as f32).abs());
            let dz = (c[2] - b.min_z as f32)
                .abs()
                .max((c[2] - b.max_z as f32).abs());
            ((dx * dx + dy * dy + dz * dz).sqrt() + 128.0).clamp(1200.0, 16000.0)
        } else {
            1200.0
        };
        let eff_tod_owned = if time_of_day.eq_ignore_ascii_case("auto") {
            compare_image
                .as_ref()
                .and_then(|p| {
                    crate::io_guard::read_file_bounded(p, 64 * 1024 * 1024, "compare image").ok()
                })
                .and_then(|bytes| crate::io_guard::decode_image_standard(&bytes).ok())
                .map(|im| {
                    let rgba = im.to_rgba8();
                    let m = crate::vision::extract_foreground_mask(&rgba, 96, 72);
                    crate::vision::arch::estimate_lighting_and_wb(&rgba, &m).inferred_time_of_day
                })
                .unwrap_or_else(|| "day".to_string())
        } else {
            time_of_day.to_string()
        };
        let matched_pose_opt = if auto_match_camera {
            if let Some(ref cmp_p) = compare_image {
                match crate::vision::arch::auto_match_camera_pose(
                    &w,
                    cmp_p,
                    &crate::raycast::CameraView::new(
                        c,
                        l,
                        eff_fov,
                        [224, 140],
                        max_dist,
                        &eff_tod_owned,
                        clip_y,
                    ),
                ) {
                    Ok((mc, mf, rep)) => {
                        c = mc;
                        eff_fov = mf;
                        Some(rep)
                    }
                    Err(_) => None,
                }
            } else {
                None
            }
        } else {
            None
        };
        let cam_view = crate::raycast::CameraView::new(
            c,
            l,
            eff_fov,
            [width, height],
            max_dist,
            &eff_tod_owned,
            clip_y,
        );
        let (png, used_renderer) = if let Some(at_sec) = anim_time_opt {
            let mut snap = w.clone_for_studio(false);
            let mut pkeys = std::collections::HashMap::new();
            crate::anim_tex::apply_anim_frame_for_render(&mut snap.palette, at_sec, &mut pkeys);
            let eff_cfg = if is_cinematic_req || is_vanilla_req || is_transparent_req {
                render_cfg.clone()
            } else {
                crate::gpu::RenderSettings::standard()
            };
            let out_res =
                crate::raycast::try_render_camera_png_with_meta(&snap, &cam_view, &eff_cfg, None);
            if !pkeys.is_empty() {
                crate::anim_tex::restore_gpu_atlas_base_frames();
            }
            let out = out_res?;
            (out.bytes, out.renderer)
        } else {
            let eff_cfg = if is_cinematic_req || is_vanilla_req || is_transparent_req {
                render_cfg.clone()
            } else {
                crate::gpu::RenderSettings::standard()
            };
            let out =
                crate::raycast::try_render_camera_png_with_meta(&w, &cam_view, &eff_cfg, None)?;
            (out.bytes, out.renderer)
        };
        let (out_png, dm_opt) = if let Some(ref cmp_p) = compare_image {
            let hud_png = crate::vision::apply_camera_overlays_png(
                &png,
                c,
                l,
                occ_b,
                clip_y,
                overlay_axes,
                false,
            );
            let (dp, mut dm) = crate::vision::compose_side_by_side_diff_with_metrics_ex(
                Some((&w, c, l, eff_fov, max_dist, clip_y)),
                &w.palette,
                cmp_p,
                &hud_png,
                overlay_grid,
                edge_overlay,
                semantic_overlay,
            )?;
            if let Some(mp) = matched_pose_opt {
                dm["auto_matched_camera"] = mp;
            }
            (dp, Some(dm))
        } else if overlay_axes || overlay_grid {
            (
                crate::vision::apply_camera_overlays_png(
                    &png,
                    c,
                    l,
                    occ_b,
                    clip_y,
                    overlay_axes,
                    overlay_grid,
                ),
                None,
            )
        } else {
            (png, None)
        };
        let audit_opt = if include_audit_req {
            let mut a = crate::weak_mode::run_craft_audit(&w, &json!({}))
                .unwrap_or_else(|e| json!({ "error": e }));
            a["world_id"] = json!(wf.id);
            a["world_rev"] = json!(snap_rev);
            a["world_uid"] = json!(snap_uid);
            a["parts_count"] = json!(snap_parts_count);
            a["snapshot_consistent"] = json!(true);
            Some(a)
        } else {
            None
        };
        (
            c,
            l,
            max_dist,
            occ_b,
            out_png,
            dm_opt,
            used_renderer,
            snap_rev,
            snap_uid,
            snap_parts_count,
            audit_opt,
        )
    };

    let cap_dir = state.exports_dir.join("captures");
    let _ = fs::create_dir_all(&cap_dir);
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let fname = format!(
        "{}_{}.png",
        label.replace(|c: char| !c.is_alphanumeric() && c != '_', "_"),
        ts
    );
    let fpath = cap_dir.join(&fname);

    let mut resp_meta = json!({
        "world_id": wf.id,
        "world_rev": snap_rev,
        "world_uid": snap_uid,
        "parts_count": snap_parts_count,
        "snapshot_consistent": true,
        "saved_path": fpath.to_string_lossy(),
        "renderer": used_renderer,
        "cam": cam,
        "look_at": look_at,
        "projection": if is_ortho_req { "ortho" } else { "perspective" },
        "clip_y": clip_y,
        "overlay_axes": overlay_axes,
        "overlay_grid": overlay_grid,
        "side_by_side_diff": compare_image.is_some(),
        "edge_overlay": edge_overlay,
        "semantic_overlay": semantic_overlay,
        "bounds": occ_bounds,
        "max_dist": used_max_dist.round(),
        "quality": if is_vanilla_req { "vanilla" } else if is_cinematic_req { "cinematic" } else { "standard" },
        "transparent": is_transparent_req,
        "resolution": [width, height]
    });
    if let Some(ref dm) = diff_metrics_opt {
        resp_meta["diff_metrics"] = dm.clone();
        // Record completed visual diff milestone into persisted RefSpec contract
        let iou_pct = dm
            .get("aligned_silhouette_iou_pct")
            .or_else(|| dm.get("silhouette_iou_pct"))
            .and_then(|v| v.as_f64())
            .map(|v| v as f32);
        let updated_spec_opt = {
            let mut w = wf.world.write();
            if let Some(ref mut spec) = w.refspec {
                spec.record_diff_check(snap_rev, iou_pct);
                Some(spec.clone())
            } else {
                None
            }
        };
        if let Some(spec) = updated_spec_opt {
            let _ = crate::refspec::save_refspec_to_project(
                &state.workflows.projects_dir,
                &wf.id,
                &spec,
            );
            resp_meta["refspec_diff_recorded"] = json!(true);
            resp_meta["refspec_sha256"] = json!(spec.refspec_sha256);
        }
    }
    if let Some(aud) = audit_opt {
        resp_meta["audit_craft"] = aud;
    }
    Ok(pack_camera_images_response(
        images_mode,
        vec![("render".to_string(), fpath, final_png)],
        resp_meta,
    ))
}

#[cfg(test)]
mod tests;
