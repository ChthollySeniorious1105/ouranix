use super::{ImageReturnMode, pack_camera_images_response, parse_user_bounds, resolve_ref_file};
use crate::projects::WorkflowEntry;
use crate::raycast::{
    CameraView, PaletteSheetOpts, compose_ref_compare, parse_ref_landmarks,
    read_reference_image_exif, render_camera_png_ex, resolve_ref_compare_render_size,
    try_render_bay_corner_sample_png, try_render_palette_sheet_png, try_render_walkthrough_3pt_png,
};
use crate::server::AppState;
use serde_json::{Value, json};
use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

pub(super) fn is_inspect_preset(preset: &str) -> bool {
    preset.eq_ignore_ascii_case("palette_sheet")
        || preset.eq_ignore_ascii_case("ref_compare")
        || preset.eq_ignore_ascii_case("walkthrough_3pt")
        || preset.eq_ignore_ascii_case("bay_corner_sample")
}

pub(super) struct InspectPresetCtx<'a> {
    pub state: Arc<AppState>,
    pub wf: Arc<WorkflowEntry>,
    pub args: &'a Value,
    pub preset: &'a str,
    pub label: &'a str,
    pub width: u32,
    pub height: u32,
    pub fov: f32,
    pub time_of_day: &'a str,
    pub clip_y: Option<i32>,
    pub front_axis: &'a str,
    pub is_ortho_req: bool,
    pub ortho_scale_opt: Option<f32>,
    pub images_mode: ImageReturnMode,
    pub lib_dir: &'a Path,
}

fn timestamp_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn safe_label(raw: &str) -> String {
    raw.replace(|c: char| !c.is_alphanumeric() && c != '_', "_")
}

pub(super) async fn handle_inspect_preset(ctx: InspectPresetCtx<'_>) -> Result<Value, String> {
    let InspectPresetCtx {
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
        lib_dir,
    } = ctx;

    let cap_dir = state.exports_dir.join("captures");
    let _ = fs::create_dir_all(&cap_dir);
    let ts = timestamp_secs();
    let lbl = safe_label(label);

    // 1. Live visual palette swatch sheet (`preset="palette_sheet"`)
    if preset.eq_ignore_ascii_case("palette_sheet") {
        let family = args
            .get("family")
            .or_else(|| args.get("hue_group"))
            .and_then(|v| v.as_str())
            .unwrap_or("all");
        let face = args.get("face").and_then(|v| v.as_str()).unwrap_or("side");
        let query = args.get("query").and_then(|v| v.as_str()).unwrap_or("");
        let blocks: Vec<String> = args
            .get("blocks")
            .or_else(|| args.get("states"))
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(|s| s.trim().to_string()))
                    .filter(|s| !s.is_empty())
                    .collect()
            })
            .unwrap_or_default();
        let tile_size = args
            .get("tile_size")
            .and_then(|v| v.as_u64())
            .unwrap_or(56)
            .clamp(32, 96) as u32;
        let cols = args
            .get("max_cols")
            .or_else(|| args.get("cols"))
            .and_then(|v| v.as_u64())
            .unwrap_or(10)
            .clamp(4, 14) as u32;
        let limit = args
            .get("limit")
            .and_then(|v| v.as_u64())
            .unwrap_or(96)
            .clamp(8, 256) as usize;
        let max_roughness = args
            .get("max_roughness")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.38) as f32;
        let exclude_gravity = args
            .get("exclude_gravity")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let include_mods = args
            .get("include_mods")
            .and_then(|v| v.as_bool())
            .unwrap_or(true);

        let (png_bytes, mut meta) = {
            let w = wf.world.read();
            try_render_palette_sheet_png(
                &w,
                &PaletteSheetOpts {
                    family,
                    face,
                    query,
                    blocks: &blocks,
                    tile_size,
                    cols,
                    limit,
                    max_roughness,
                    exclude_gravity,
                    include_mods,
                },
            )?
        };
        meta["world_id"] = json!(wf.id);
        let fpath = cap_dir.join(format!("{}_palette_sheet_{}.png", lbl, ts));
        return Ok(pack_camera_images_response(
            images_mode,
            vec![("palette_sheet".to_string(), fpath, png_bytes)],
            meta,
        ));
    }

    // 2. Same-frame side-by-side + adjustable alpha overlay + landmark alignment check (`preset="ref_compare"`)
    if preset.eq_ignore_ascii_case("ref_compare") {
        let ref_raw = args
            .get("reference_path")
            .or_else(|| args.get("reference_image"))
            .or_else(|| args.get("compare_image"))
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                "preset='ref_compare' requires `reference_path` (or `reference_image`) pointing to a local reference image."
                    .to_string()
            })?;
        let ref_path = resolve_ref_file(&state, lib_dir, ref_raw, "ref_compare reference image")?;
        let ref_img = read_reference_image_exif(&ref_path)?;
        let (ref_w, ref_h) = ref_img.dimensions();

        let explicit_w = args.get("width").and_then(|v| v.as_u64()).map(|v| v as u32);
        let explicit_h = args
            .get("height")
            .and_then(|v| v.as_u64())
            .map(|v| v as u32);
        let (rw, rh) = resolve_ref_compare_render_size(ref_w, ref_h, explicit_w, explicit_h)?;

        let landmarks = if let Some(lv) = args.get("landmarks").filter(|v| !v.is_null()) {
            parse_ref_landmarks(lv)?
        } else {
            Vec::new()
        };
        let overlay_alpha = args
            .get("overlay_alpha")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.45) as f32;
        let quality_s = args
            .get("quality")
            .and_then(|v| v.as_str())
            .unwrap_or("vanilla")
            .trim()
            .to_ascii_lowercase();
        let render_cfg = match quality_s.as_str() {
            "cinematic" => crate::gpu::RenderSettings::cinematic(),
            "standard" => crate::gpu::RenderSettings::standard(),
            _ => crate::gpu::RenderSettings::vanilla(),
        };
        let ref_view_name = args
            .get("ref_view")
            .and_then(|v| v.as_str())
            .unwrap_or("front");
        let user_bounds = parse_user_bounds(args);

        let (cam, look_at, render_png, snap_rev) = {
            let w = wf.world.read();
            let occ_b = user_bounds
                .or_else(|| w.occupied_bounds())
                .unwrap_or([-12, 64, -12, 12, 80, 12]);
            let aspect = rw as f32 / rh.max(1) as f32;
            let explicit_cam = args
                .get("cam")
                .and_then(|v| v.as_array())
                .filter(|a| a.len() >= 3)
                .map(|ca| {
                    [
                        ca[0].as_f64().unwrap_or(0.0) as f32,
                        ca[1].as_f64().unwrap_or(80.0) as f32,
                        ca[2].as_f64().unwrap_or(40.0) as f32,
                    ]
                });
            let explicit_look = args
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
            let (c, l, mut eff_fov, md) = match (explicit_cam, explicit_look) {
                (Some(c0), Some(l0)) => {
                    let f0 = if is_ortho_req {
                        let span_est = ((occ_b[3] - occ_b[0])
                            .max(occ_b[4] - occ_b[1])
                            .max(occ_b[5] - occ_b[2])
                            as f32)
                            .max(8.0);
                        -ortho_scale_opt.unwrap_or(span_est * 0.65)
                    } else {
                        fov
                    };
                    let d = ((c0[0] - l0[0]).powi(2)
                        + (c0[1] - l0[1]).powi(2)
                        + (c0[2] - l0[2]).powi(2))
                    .sqrt();
                    (c0, l0, f0, (d * 3.5 + 128.0).clamp(256.0, 16000.0))
                }
                _ => {
                    let (c0, l0, f0, md0) = crate::raycast::camera_for_named_view(
                        occ_b,
                        ref_view_name,
                        front_axis,
                        is_ortho_req,
                        fov,
                        aspect,
                    );
                    (c0, l0, f0, md0)
                }
            };
            if is_ortho_req && let Some(os) = ortho_scale_opt {
                eff_fov = -os.abs();
            }
            let view = CameraView::new(c, l, eff_fov, [rw, rh], md, time_of_day, clip_y);
            let png = render_camera_png_ex(&w, &view, &render_cfg, None);
            (c, l, png, w.revision)
        };

        let mut cmp = compose_ref_compare(&ref_img, &render_png, &landmarks, overlay_alpha)?;
        cmp.meta["world_id"] = json!(wf.id);
        cmp.meta["world_rev"] = json!(snap_rev);
        cmp.meta["reference_path"] = json!(ref_path.to_string_lossy());
        cmp.meta["cam"] = json!(cam);
        cmp.meta["look_at"] = json!(look_at);
        cmp.meta["quality"] = json!(quality_s);

        let side_by_side_path =
            cap_dir.join(format!("{}_ref_compare_side_by_side_{}.png", lbl, ts));
        let alpha_overlay_path =
            cap_dir.join(format!("{}_ref_compare_alpha_overlay_{}.png", lbl, ts));
        cmp.meta["side_by_side_path"] = json!(side_by_side_path.to_string_lossy());
        cmp.meta["alpha_overlay_path"] = json!(alpha_overlay_path.to_string_lossy());
        return Ok(pack_camera_images_response(
            images_mode,
            vec![
                (
                    "ref_compare_side_by_side".to_string(),
                    side_by_side_path,
                    cmp.side_by_side_png,
                ),
                (
                    "ref_compare_alpha_overlay".to_string(),
                    alpha_overlay_path,
                    cmp.alpha_overlay_png,
                ),
            ],
            cmp.meta,
        ));
    }

    // 3. 1.62m 3-Point Walkthrough (`preset="walkthrough_3pt"`) & Single-Bay + Corner Prototype (`preset="bay_corner_sample"`)
    let user_bounds = parse_user_bounds(args);
    let is_walk = preset.eq_ignore_ascii_case("walkthrough_3pt");
    let quality_s = args
        .get("quality")
        .and_then(|v| v.as_str())
        .unwrap_or(if is_walk { "standard" } else { "vanilla" });
    let walk_start = args
        .get("walk_start")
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
        });

    let (png_bytes, mut meta) = {
        let w = wf.world.read();
        let b = user_bounds
            .or_else(|| w.occupied_bounds())
            .unwrap_or([-12, 64, -12, 12, 80, 12]);
        if is_walk {
            let eff_w = if args.get("width").is_some() {
                width
            } else {
                1260
            };
            let eff_h = if args.get("height").is_some() {
                height
            } else {
                420
            };
            try_render_walkthrough_3pt_png(
                &w,
                b,
                front_axis,
                walk_start,
                eff_w,
                eff_h,
                time_of_day,
                quality_s,
            )?
        } else {
            let eff_w = if args.get("width").is_some() {
                width
            } else {
                1024
            };
            let eff_h = if args.get("height").is_some() {
                height
            } else {
                512
            };
            try_render_bay_corner_sample_png(
                &w,
                b,
                front_axis,
                eff_w,
                eff_h,
                time_of_day,
                quality_s,
            )?
        }
    };
    meta["world_id"] = json!(wf.id);
    let tag = if is_walk {
        "walkthrough_3pt"
    } else {
        "bay_corner_sample"
    };
    let fpath = cap_dir.join(format!("{}_{}_{}.png", lbl, tag, ts));
    Ok(pack_camera_images_response(
        images_mode,
        vec![(tag.to_string(), fpath, png_bytes)],
        meta,
    ))
}
