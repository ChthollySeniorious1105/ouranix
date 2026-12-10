use super::text_ok;
use crate::raycast::render_camera_png;
use crate::server::{AppState, broadcast_workflow_dirty};
use base64::Engine;
use serde_json::{Value, json};
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy, PartialEq, Eq)]
enum ImageReturnMode {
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
fn pack_camera_images_response(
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
    let resolve_ref_file = |raw: &str, lbl: &str| {
        crate::io_guard::resolve_user_path_for_mode(
            state.allow_remote,
            &[&state.exports_dir, &state.workflows.projects_dir, &lib_dir],
            raw,
            false,
            true,
            lbl,
        )
    };
    let compare_image = match args
        .get("compare_image")
        .and_then(|v| v.as_str())
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
    {
        Some(raw) => Some(resolve_ref_file(raw, "compare_image")?),
        None => None,
    };

    type ParsedViewsWithFlags = (
        Vec<crate::vision::MultiViewInput>,
        Vec<(Option<String>, Option<String>)>,
    );
    let parse_views_list_ex = |default_view: &str| -> Result<ParsedViewsWithFlags, String> {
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
            let resolved_p = resolve_ref_file(p, "multiview reference image")?;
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
    };
    let parse_views_list = || -> Result<Vec<crate::vision::MultiViewInput>, String> {
        Ok(parse_views_list_ex("front")?.0)
    };

    let parse_user_bounds = || {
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
    };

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

    // 1A. Multi-View Reference Intake Board + Auto-Curation (`image_dir` / `auto_curate`) + Fused Albedo Palette
    if preset.eq_ignore_ascii_case("analyze_multiview") {
        let mut views_in = parse_views_list()?;
        let img_dir_opt = args
            .get("image_dir")
            .and_then(|v| v.as_str())
            .map(|s| s.trim())
            .filter(|s| !s.is_empty());
        if let Some(dir_s) = img_dir_opt {
            let resolved_dir = crate::io_guard::resolve_user_path_for_mode(
                state.allow_remote,
                &[&state.exports_dir, &state.workflows.projects_dir, &lib_dir],
                dir_s,
                true,
                false,
                "reference image_dir",
            )?;
            let mut dir_imgs = crate::vision::arch::list_images_in_dir(&resolved_dir)?;
            views_in.append(&mut dir_imgs);
        }
        let max_views = args
            .get("max_views")
            .and_then(|v| v.as_u64())
            .unwrap_or(6)
            .clamp(2, 12) as usize;
        let auto_curate = args
            .get("auto_curate")
            .and_then(|v| v.as_bool())
            .unwrap_or(false)
            || img_dir_opt.is_some()
            || views_in.len() > max_views;
        let (selected_views, curation_meta) = if auto_curate && views_in.len() >= 2 {
            let (sv, cm) = crate::vision::arch::curate_multiview_candidates(&views_in, max_views)?;
            (sv, Some(cm))
        } else {
            (views_in, None)
        };
        let (png_bytes, mut meta) = {
            let w = wf.world.read();
            crate::vision::analyze_multiview_references(
                &w.palette,
                &selected_views,
                width.max(1280),
                height.max(760),
            )?
        };
        if let Some(cm) = curation_meta {
            meta["curated_selection"] = cm;
        }
        let cap_dir = state.exports_dir.join("captures");
        let _ = fs::create_dir_all(&cap_dir);
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let safe_lbl = label.replace(|c: char| !c.is_alphanumeric() && c != '_', "_");
        let fpath = cap_dir.join(format!("{}_multiview_ref_{}.png", safe_lbl, ts));
        let declared_pose = args
            .get("pose")
            .or_else(|| args.get("camera_pose"))
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let refspec = {
            let mut w = wf.world.write();
            let spec = crate::refspec::RefSpec::from_multiview(
                &wf.id,
                &selected_views,
                &meta,
                declared_pose,
                w.refspec.as_ref().and_then(|r| r.hull_status.clone()),
                w.refspec.as_ref(),
            );
            w.refspec = Some(spec.clone());
            spec
        };
        if let Ok(rs_path) =
            crate::refspec::save_refspec_to_project(&state.workflows.projects_dir, &wf.id, &refspec)
        {
            meta["refspec_path"] = json!(rs_path.to_string_lossy());
        }
        meta["refspec_sha256"] = json!(refspec.refspec_sha256);
        meta["refspec"] = serde_json::to_value(&refspec).unwrap_or(Value::Null);
        meta["world_id"] = json!(wf.id);
        return Ok(pack_camera_images_response(
            images_mode,
            vec![("multiview_ref".to_string(), fpath, png_bytes)],
            meta,
        ));
    }

    // 1B. Multi-View Silhouette Visual Hull 3D Envelope (`visual_hull` + strict pose gate + structure-only fallback)
    if preset.eq_ignore_ascii_case("visual_hull") {
        let (views_in, per_view_flags) = parse_views_list_ex("")?;
        let top_pose = args
            .get("pose")
            .or_else(|| args.get("camera_pose"))
            .and_then(|v| v.as_str());
        if let Err(refusal_reason) = crate::vision::validate_visual_hull_poses(
            &views_in,
            top_pose,
            explicit_projection_arg,
            &per_view_flags,
        ) {
            let structure_only = if !views_in.is_empty() {
                let w = wf.world.read();
                crate::vision::analyze_views_structure_only(&w.palette, &views_in)?
            } else {
                json!({ "mode": "structure_only", "view_count": 0, "views": [] })
            };
            let mut meta = json!({
                "preset": "visual_hull",
                "world_id": wf.id,
                "hull_computed": false,
                "hull_status": "refused_unknown_pose",
                "degraded_to": "structure_only",
                "refusal_reason": refusal_reason,
                "required_views": ["front", "side (left|right)", "back", "top"],
                "guide_blocks_placed": 0,
                "message": format!(
                    "Visual hull refused (需要正/侧/背/顶正交视图，不支持未知视角、3/4透视或手机随拍): {}. Degraded to structure-only analysis.",
                    refusal_reason
                ),
                "structure_only": structure_only,
            });
            if !views_in.is_empty() {
                let refspec = {
                    let mut w = wf.world.write();
                    let spec = crate::refspec::RefSpec::from_multiview(
                        &wf.id,
                        &views_in,
                        &meta,
                        Some(
                            top_pose
                                .map(str::trim)
                                .filter(|s| !s.is_empty())
                                .unwrap_or("unknown_or_non_ortho")
                                .to_string(),
                        ),
                        Some("refused_unknown_pose".to_string()),
                        w.refspec.as_ref(),
                    );
                    w.refspec = Some(spec.clone());
                    spec
                };
                if let Ok(rs_path) = crate::refspec::save_refspec_to_project(
                    &state.workflows.projects_dir,
                    &wf.id,
                    &refspec,
                ) {
                    meta["refspec_path"] = json!(rs_path.to_string_lossy());
                }
                meta["refspec_sha256"] = json!(refspec.refspec_sha256);
            }
            return Ok(pack_camera_images_response(
                ImageReturnMode::None,
                Vec::new(),
                meta,
            ));
        }

        let target_w = args
            .get("target_width")
            .and_then(|v| v.as_i64())
            .unwrap_or(24) as i32;
        let place_guide = args
            .get("place_guide")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let colorize_hull = args
            .get("colorize_hull")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let (png_bytes, mut meta, voxels) =
            crate::vision::compute_visual_hull(&views_in, target_w)?;
        meta["hull_computed"] = json!(true);
        meta["hull_status"] = json!("computed_ortho");
        let dims = [
            meta["derived_dims_whd"][0].as_u64().unwrap_or(16) as usize,
            meta["derived_dims_whd"][1].as_u64().unwrap_or(16) as usize,
            meta["derived_dims_whd"][2].as_u64().unwrap_or(16) as usize,
        ];
        let colorized_opt = if colorize_hull && !voxels.is_empty() {
            let w = wf.world.read();
            let (cvox, cpng, cmeta) =
                crate::vision::arch::colorize_visual_hull(&w.palette, &views_in, &voxels, dims)?;
            meta["colorized_hull"] = cmeta;
            Some((cvox, cpng))
        } else {
            None
        };

        if place_guide && !voxels.is_empty() {
            let (ox, oy, oz) = if let Some(oa) = args.get("origin").and_then(|v| v.as_array()) {
                (
                    oa.first().and_then(|v| v.as_i64()).unwrap_or(0) as i32,
                    oa.get(1).and_then(|v| v.as_i64()).unwrap_or(64) as i32,
                    oa.get(2).and_then(|v| v.as_i64()).unwrap_or(0) as i32,
                )
            } else {
                (0, 64, 0)
            };
            let (dirty, placed_cnt) = if let Some((ref cvox, _)) = colorized_opt {
                let d = {
                    let mut w = wf.world.write();
                    w.begin_tx("visual_hull_colorized_guide", cvox.len() > 60_000);
                    for ([vx, vy, vz], bname) in cvox {
                        let bid = w.palette.get_or_insert(bname);
                        w.set_id(ox + vx, oy + vy, oz + vz, bid);
                    }
                    w.commit_tx()
                };
                (d, cvox.len())
            } else {
                let d = {
                    let mut w = wf.world.write();
                    let gid = w.palette.get_or_insert("light_gray_stained_glass");
                    w.begin_tx("visual_hull_guide", voxels.len() > 60_000);
                    for [vx, vy, vz] in &voxels {
                        w.set_id(ox + vx, oy + vy, oz + vz, gid);
                    }
                    w.commit_tx()
                };
                (d, voxels.len())
            };
            broadcast_workflow_dirty(
                &state,
                &wf,
                dirty,
                if colorize_hull {
                    "Visual Hull 彩色原版体素参考壳"
                } else {
                    "Visual Hull 3D 轮廓参考笼"
                },
            );
            meta["guide_placed_origin"] = json!([ox, oy, oz]);
            meta["guide_blocks_placed"] = json!(placed_cnt);
        }
        let cap_dir = state.exports_dir.join("captures");
        let _ = fs::create_dir_all(&cap_dir);
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let safe_lbl = label.replace(|c: char| !c.is_alphanumeric() && c != '_', "_");
        let fpath = cap_dir.join(format!("{}_visual_hull_{}.png", safe_lbl, ts));
        meta["world_id"] = json!(wf.id);
        let mut img_entries = vec![("visual_hull".to_string(), fpath, png_bytes)];
        if let Some((_, cpng)) = colorized_opt {
            let cpath = cap_dir.join(format!("{}_visual_hull_color_{}.png", safe_lbl, ts));
            meta["colorized_saved_path"] = json!(cpath.to_string_lossy());
            img_entries.push(("visual_hull_color".to_string(), cpath, cpng));
        }
        return Ok(pack_camera_images_response(images_mode, img_entries, meta));
    }

    // 1C. Multi-View Sync Visual Diff Matrix (`multiview_diff` + auto_match_camera + semantic diff + Z-buffer 3D fix boxes!)
    if preset.eq_ignore_ascii_case("multiview_diff") {
        let raw_views = args
            .get("views")
            .and_then(|v| v.as_array())
            .ok_or("preset='multiview_diff' requires 'views' array of {ref, view, ...}")?;
        if raw_views.is_empty() {
            return Err("preset='multiview_diff' requires at least 1 entry in 'views'".into());
        }
        let user_bounds = parse_user_bounds();
        let pw = (width / 2).clamp(320, 640);
        let ph = ((pw as f32 * 0.625).round() as u32).clamp(200, 420);
        let aspect = pw as f32 / ph as f32;

        let (final_png, mut meta) = {
            let w = wf.world.read();
            let b = user_bounds
                .or_else(|| w.occupied_bounds())
                .unwrap_or([-12, 64, -12, 12, 80, 12]);
            type RenderedCamEntry = (
                String,
                PathBuf,
                Vec<u8>,
                crate::vision::CamPoseTuple,
                Option<Value>,
            );
            let mut rendered: Vec<RenderedCamEntry> = Vec::with_capacity(raw_views.len().min(6));
            for item in raw_views.iter().take(6) {
                let ref_raw = item
                            .get("ref")
                            .or_else(|| item.get("reference_image"))
                            .or_else(|| item.get("path"))
                            .and_then(|v| v.as_str())
                            .map(|s| s.trim())
                            .filter(|s| !s.is_empty())
                            .ok_or("Each entry in multiview_diff 'views' requires 'ref' (or 'reference_image') path")?;
                let ref_resolved = resolve_ref_file(ref_raw, "multiview_diff ref")?;
                let vname = item
                    .get("view")
                    .and_then(|v| v.as_str())
                    .unwrap_or("front")
                    .trim();
                let v_tod_raw = item
                    .get("time_of_day")
                    .and_then(|v| v.as_str())
                    .unwrap_or(time_of_day);
                let v_tod_owned = if v_tod_raw.eq_ignore_ascii_case("auto") {
                    crate::io_guard::read_file_bounded(
                        &ref_resolved,
                        64 * 1024 * 1024,
                        "multiview ref",
                    )
                    .ok()
                    .and_then(|bytes| crate::io_guard::decode_image_standard(&bytes).ok())
                    .map(|im| {
                        let rgba = im.to_rgba8();
                        let m = crate::vision::extract_foreground_mask(&rgba, 96, 72);
                        crate::vision::arch::estimate_lighting_and_wb(&rgba, &m)
                            .inferred_time_of_day
                    })
                    .unwrap_or_else(|| "day".to_string())
                } else {
                    v_tod_raw.to_string()
                };
                let v_fov = item
                    .get("fov")
                    .and_then(|v| v.as_f64())
                    .map(|v| v as f32)
                    .unwrap_or(fov);
                let v_ortho = item
                    .get("projection")
                    .and_then(|v| v.as_str())
                    .map(|s| {
                        s.eq_ignore_ascii_case("ortho") || s.eq_ignore_ascii_case("orthographic")
                    })
                    .unwrap_or(is_ortho_req);

                let (mut vc, vl, mut vf, vmax) = if let (Some(ca), Some(la)) = (
                    item.get("cam").and_then(|v| v.as_array()),
                    item.get("look_at").and_then(|v| v.as_array()),
                ) {
                    let c = [
                        ca[0].as_f64().unwrap_or(0.0) as f32,
                        ca[1].as_f64().unwrap_or(80.0) as f32,
                        ca[2].as_f64().unwrap_or(20.0) as f32,
                    ];
                    let l = [
                        la[0].as_f64().unwrap_or(0.0) as f32,
                        la[1].as_f64().unwrap_or(68.0) as f32,
                        la[2].as_f64().unwrap_or(0.0) as f32,
                    ];
                    let eff_f = if v_ortho {
                        -ortho_scale_opt.unwrap_or(
                            ((b[4] - b[1]).max(b[3] - b[0]).max(b[5] - b[2]) as f32 * 0.65)
                                .max(4.0),
                        )
                    } else {
                        v_fov
                    };
                    (c, l, eff_f, 1600.0)
                } else {
                    crate::raycast::camera_for_named_view(
                        b, vname, front_axis, v_ortho, v_fov, aspect,
                    )
                };
                let matched_pose = if auto_match_camera {
                    match crate::vision::arch::auto_match_camera_pose(
                        &w,
                        &ref_resolved,
                        &crate::raycast::CameraView::new(
                            vc,
                            vl,
                            vf,
                            [224, 140],
                            vmax,
                            &v_tod_owned,
                            clip_y,
                        ),
                    ) {
                        Ok((mc, mf, rep)) => {
                            vc = mc;
                            vf = mf;
                            Some(rep)
                        }
                        Err(_) => None,
                    }
                } else {
                    None
                };
                let png = render_camera_png(
                    &w,
                    &crate::raycast::CameraView::new(
                        vc,
                        vl,
                        vf,
                        [pw, ph],
                        vmax,
                        &v_tod_owned,
                        clip_y,
                    ),
                );
                let png_hud = crate::vision::apply_camera_overlays_png(
                    &png,
                    vc,
                    vl,
                    Some(b),
                    clip_y,
                    overlay_axes,
                    false,
                );
                rendered.push((
                    vname.to_string(),
                    ref_resolved,
                    png_hud,
                    (vc, vl, vf, vmax, clip_y),
                    matched_pose,
                ));
            }
            let items_ex: Vec<crate::vision::MultiViewDiffItem<'_>> = rendered
                .iter()
                .map(
                    |(vn, rp, bytes, cam_t, mp)| crate::vision::MultiViewDiffItem {
                        view: vn.as_str(),
                        ref_path: rp.as_path(),
                        render_png: bytes.as_slice(),
                        cam: Some(*cam_t),
                        matched_pose: mp.clone(),
                    },
                )
                .collect();
            crate::vision::compose_multiview_diff_ex(
                Some(&w),
                &w.palette,
                &items_ex,
                overlay_grid,
                edge_overlay,
                semantic_overlay,
            )?
        };

        let cap_dir = state.exports_dir.join("captures");
        let _ = fs::create_dir_all(&cap_dir);
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let safe_lbl = label.replace(|c: char| !c.is_alphanumeric() && c != '_', "_");
        let fpath = cap_dir.join(format!("{}_multiview_diff_{}.png", safe_lbl, ts));
        meta["world_id"] = json!(wf.id);
        meta["front_axis"] = json!(front_axis);
        // Record completed visual diff milestone into persisted RefSpec contract
        let avg_iou = meta
            .get("mean_aligned_silhouette_iou_pct")
            .or_else(|| meta.get("mean_silhouette_iou_pct"))
            .and_then(|v| v.as_f64())
            .map(|v| v as f32);
        let updated_spec_opt = {
            let mut w = wf.world.write();
            let rev = w.revision;
            if let Some(ref mut spec) = w.refspec {
                spec.record_diff_check(rev, avg_iou);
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
            meta["refspec_diff_recorded"] = json!(true);
            meta["refspec_sha256"] = json!(spec.refspec_sha256);
        }
        return Ok(pack_camera_images_response(
            images_mode,
            vec![("multiview_diff".to_string(), fpath, final_png)],
            meta,
        ));
    }

    // 1D. Single-Image Reference Active Vision Analyzer (A1-C3 Grid + FG-Focused 2x2 Crops + Sobel Edges + Geometry + Oklab!)
    if preset.eq_ignore_ascii_case("analyze_ref")
        || (preset.is_empty()
            && args
                .get("reference_image")
                .and_then(|v| v.as_str())
                .map(|s| !s.trim().is_empty())
                .unwrap_or(false))
    {
        let ref_resolved = if let Some(ref_s) = args
            .get("reference_image")
            .and_then(|v| v.as_str())
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
        {
            resolve_ref_file(ref_s, "reference_image")?
        } else if let Some(cmp_p) = compare_image.clone() {
            cmp_p
        } else {
            return Err(
                "preset='analyze_ref' requires 'reference_image' (local path to PNG/JPG/WebP/BMP)"
                    .to_string(),
            );
        };
        let ref_view = args
            .get("ref_view")
            .and_then(|v| v.as_str())
            .unwrap_or("both");
        let tile_opt = args
            .get("tile")
            .and_then(|v| v.as_str())
            .map(|s| s.trim())
            .filter(|s| !s.is_empty());
        let crop_opt = args.get("crop").and_then(|v| v.as_array()).and_then(|a| {
            if a.len() == 4 {
                Some([
                    a[0].as_f64()? as f32,
                    a[1].as_f64()? as f32,
                    a[2].as_f64()? as f32,
                    a[3].as_f64()? as f32,
                ])
            } else {
                None
            }
        });
        let (imgs, mut meta) = {
            let w = wf.world.read();
            crate::vision::analyze_reference_image_with_opts(
                &w.palette,
                &ref_resolved,
                ref_view,
                crop_opt,
                tile_opt,
                [width, height],
                images_mode != ImageReturnMode::None,
            )?
        };
        let cap_dir = state.exports_dir.join("captures");
        let _ = fs::create_dir_all(&cap_dir);
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let safe_lbl = label.replace(|c: char| !c.is_alphanumeric() && c != '_', "_");
        let entries: Vec<(String, PathBuf, Vec<u8>)> = imgs
            .into_iter()
            .map(|(tag, png_bytes)| {
                let fpath = cap_dir.join(format!("{}_ref_{}_{}.png", safe_lbl, tag, ts));
                (tag, fpath, png_bytes)
            })
            .collect();
        // Persist RefSpec to `projects/<world_id>/refspec.json` + live `World.refspec` (skip overwrite on pure ROI zoom!)
        if meta.get("mode").and_then(|v| v.as_str()) != Some("zoom") {
            let declared_pose = args
                .get("pose")
                .or_else(|| args.get("camera_pose"))
                .and_then(|v| v.as_str())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            let refspec = {
                let mut w = wf.world.write();
                let spec = crate::refspec::RefSpec::from_analyze_ref(
                    &wf.id,
                    &ref_resolved,
                    &meta,
                    declared_pose,
                    w.refspec.as_ref(),
                );
                w.refspec = Some(spec.clone());
                spec
            };
            if let Ok(rs_path) = crate::refspec::save_refspec_to_project(
                &state.workflows.projects_dir,
                &wf.id,
                &refspec,
            ) {
                meta["refspec_path"] = json!(rs_path.to_string_lossy());
            }
            meta["refspec_sha256"] = json!(refspec.refspec_sha256);
            if let Some(src0) = refspec.sources.first() {
                meta["image_sha256"] = json!(src0.sha256);
            }
            meta["refspec"] = serde_json::to_value(&refspec).unwrap_or(Value::Null);
        }
        meta["world_id"] = json!(wf.id);
        return Ok(pack_camera_images_response(images_mode, entries, meta));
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
                        &[&bgm_dir],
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
mod tests {
    use super::*;
    use crate::server::make_test_app_state;
    use serde_json::json;

    #[tokio::test]
    async fn test_tool_camera_ascii_views_on_populated_world() {
        let (st, tmp) = make_test_app_state("mcp_tool_camera");
        {
            let wf = st.workflows.get_or_create(Some("ut_cam"), None);
            let mut w = wf.world.write();
            let stone = w.palette.get_or_insert("stone_bricks");
            for x in -3..=3 {
                for y in 64..=68 {
                    for z in -3..=3 {
                        w.set_id(x, y, z, stone);
                    }
                }
            }
        }

        let res = handle_capture_camera(
            st.clone(),
            &json!({"preset": "ascii_views", "max_cols": 24, "max_rows": 14}),
            Some("ut_cam"),
        )
        .await
        .expect("ascii_views preset should succeed on populated world");
        let txt = res["content"][0]["text"].as_str().unwrap_or("");
        assert!(
            !txt.is_empty(),
            "ascii_views must return non-empty text output"
        );

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[tokio::test]
    async fn test_remote_mode_confines_camera_reference_and_bgm_paths() {
        let (st, tmp) = crate::server::make_test_app_state_with_remote("mcp_cam_remote", true);
        let outside_dir =
            std::env::temp_dir().join(format!("ouranix_cam_out_{}", crate::projects::now_unix()));
        let _ = std::fs::create_dir_all(&outside_dir);
        let outside_img = outside_dir.join("ref.png");
        std::fs::write(&outside_img, b"PNG").unwrap();

        let err_ref = handle_capture_camera(
            st.clone(),
            &json!({"preset": "analyze_ref", "reference_image": outside_img.to_string_lossy().to_string()}),
            Some("ut_cam_rem"),
        )
        .await
        .expect_err("Remote mode must reject outside reference_image");
        assert!(err_ref.contains("Remote mode"), "{}", err_ref);

        let err_dir = handle_capture_camera(
            st.clone(),
            &json!({"preset": "analyze_multiview", "image_dir": outside_dir.to_string_lossy().to_string()}),
            Some("ut_cam_rem"),
        )
        .await
        .expect_err("Remote mode must reject outside image_dir");
        assert!(err_dir.contains("Remote mode"), "{}", err_dir);

        let err_bgm_flag = handle_capture_camera(
            st.clone(),
            &json!({"preset": "studio_poster", "bgm_path": "-f lavfi"}),
            Some("ut_cam_rem"),
        )
        .await
        .expect_err("Leading '-' in bgm_path must be rejected");
        assert!(err_bgm_flag.contains("Leading '-'"), "{}", err_bgm_flag);

        let _ = std::fs::remove_dir_all(&outside_dir);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    fn write_synthetic_facade_png(path: &std::path::Path, w: u32, h: u32) {
        let mut img: image::RgbaImage =
            image::ImageBuffer::from_pixel(w, h, image::Rgba([140, 185, 235, 255]));
        // Draw pitched roof triangle + 5-bay columned facade
        let x0 = w / 6;
        let x1 = w - w / 6;
        let y_roof_top = h / 6;
        let y_eave = h / 2;
        let y_base = h - h / 8;
        let cx = (x0 + x1) / 2;
        for y in y_roof_top..=y_eave {
            let t = (y - y_roof_top) as f32 / (y_eave - y_roof_top).max(1) as f32;
            let half = ((x1 - x0) as f32 * 0.5 * t) as u32;
            for x in cx.saturating_sub(half)..=(cx + half).min(w - 1) {
                img.put_pixel(x, y, image::Rgba([62, 68, 82, 255]));
            }
        }
        for y in y_eave..=y_base {
            for x in x0..=x1 {
                img.put_pixel(x, y, image::Rgba([225, 218, 205, 255]));
            }
        }
        // 6 dark vertical columns -> 5 bays
        let span = x1 - x0;
        for i in 0..=5 {
            let px = x0 + (span * i) / 5;
            for dx in 0..4 {
                for y in y_eave..=y_base {
                    img.put_pixel((px + dx).min(x1), y, image::Rgba([92, 54, 36, 255]));
                }
            }
        }
        let mut buf = Vec::new();
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut std::io::Cursor::new(&mut buf), image::ImageFormat::Png)
            .unwrap();
        std::fs::write(path, &buf).unwrap();
    }

    #[tokio::test]
    async fn test_analyze_ref_images_modes_refspec_persistence_contract_and_visual_hull_pose_gate()
    {
        let (st, tmp) = make_test_app_state("refspec_contract_e2e");
        let ref_path = st.exports_dir.join("test_5bay_hall.png");
        write_synthetic_facade_png(&ref_path, 640, 420);

        // 1. Default `analyze_ref(ref_view="all")` MUST default to `images="paths"` (ZERO inline base64!)
        //    and MUST persist `projects/<world_id>/refspec.json` with SHA-256!
        let r_paths = handle_capture_camera(
            st.clone(),
            &json!({
                "preset": "analyze_ref",
                "reference_image": ref_path.to_string_lossy(),
                "ref_view": "all",
                "width": 640,
                "height": 420
            }),
            Some("ref_w1"),
        )
        .await
        .expect("analyze_ref paths mode should succeed");
        let c_paths = r_paths["content"].as_array().unwrap();
        assert_eq!(
            c_paths.len(),
            1,
            "Default images='paths' must return ONLY 1 text content block (no inline base64)"
        );
        assert_eq!(c_paths[0]["type"], "text");
        let j_paths: Value = serde_json::from_str(c_paths[0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(j_paths["images_mode"], "paths");
        let imgs_arr = j_paths["images"].as_array().unwrap();
        assert_eq!(imgs_arr.len(), 4, "ref_view='all' writes 4 PNGs to disk");
        for item in imgs_arr {
            let p = item["path"].as_str().unwrap();
            assert!(
                std::path::Path::new(p).is_file(),
                "Saved analysis image must exist on disk: {}",
                p
            );
        }
        let rs_path = j_paths["refspec_path"].as_str().unwrap();
        assert!(
            std::path::Path::new(rs_path).is_file(),
            "refspec.json must be written inside project dir: {}",
            rs_path
        );
        let rs_sha = j_paths["refspec_sha256"].as_str().unwrap().to_string();
        assert_eq!(rs_sha.len(), 64, "refspec_sha256 must be full SHA-256 hex");
        assert_eq!(
            j_paths["image_sha256"].as_str().unwrap().len(),
            64,
            "image_sha256 must be full SHA-256 hex"
        );

        // 2. `images="none"` returns 0 saved images while still returning full structural JSON
        let r_none = handle_capture_camera(
            st.clone(),
            &json!({
                "preset": "analyze_ref",
                "reference_image": ref_path.to_string_lossy(),
                "ref_view": "all",
                "images": "none"
            }),
            Some("ref_w1"),
        )
        .await
        .unwrap();
        assert_eq!(r_none["content"].as_array().unwrap().len(), 1);
        let j_none: Value =
            serde_json::from_str(r_none["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(j_none["images_mode"], "none");
        assert!(j_none["images"].as_array().unwrap().is_empty());
        assert!(j_none["architectural_structure"]["roof_pitch_deg"].is_number());

        // 3. `images="inline"` explicitly opts into MCP inline image blocks
        let r_inline = handle_capture_camera(
            st.clone(),
            &json!({
                "preset": "analyze_ref",
                "reference_image": ref_path.to_string_lossy(),
                "ref_view": "grid",
                "images": "inline"
            }),
            Some("ref_w1"),
        )
        .await
        .unwrap();
        let c_in = r_inline["content"].as_array().unwrap();
        assert_eq!(c_in.len(), 2);
        assert_eq!(c_in[0]["type"], "image");
        assert_eq!(c_in[1]["type"], "text");

        // 4. Pure-TCP `analyze_ref(ref_view="all")` MUST NEVER blow up into 7MB truncated blob!
        let mut sess = Some("ref_tcp".to_string());
        let mut last_pv: Option<String> = None;
        let tcp_res = crate::tcp_weak::handle_tcp_request(
            st.clone(),
            json!({
                "id": 10,
                "op": "analyze_ref",
                "world": "ref_tcp",
                "args": {
                    "reference_image": ref_path.to_string_lossy(),
                    "ref_view": "all",
                    "width": 1280,
                    "height": 840
                }
            }),
            &mut sess,
            &mut last_pv,
        )
        .await;
        assert_eq!(tcp_res["ok"], true, "TCP analyze_ref failed: {}", tcp_res);
        let tcp_json_len = serde_json::to_string(&tcp_res).unwrap().len();
        assert!(
            tcp_json_len < 16_384,
            "TCP analyze_ref receipt must be compact (<16KB), got {} chars",
            tcp_json_len
        );
        assert_eq!(tcp_res["data"]["images_mode"], "paths");
        assert_eq!(tcp_res["data"]["images"].as_array().unwrap().len(), 4);
        assert!(tcp_res["data"]["architectural_structure"]["detected_horizontal_bays"].is_number());
        assert!(tcp_res["data"]["refspec_sha256"].as_str().unwrap().len() == 64);

        // 5. Visual Hull MUST refuse unknown/omitted/3-4/perspective/single-axis poses & degrade to structure-only!
        let r_hull_bad = handle_capture_camera(
            st.clone(),
            &json!({
                "preset": "visual_hull",
                "place_guide": true,
                "views": [
                    { "ref": ref_path.to_string_lossy(), "view": "front_right" },
                    { "ref": ref_path.to_string_lossy() }
                ]
            }),
            Some("ref_w1"),
        )
        .await
        .expect("visual_hull should degrade cleanly rather than crash");
        let j_hb: Value =
            serde_json::from_str(r_hull_bad["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(j_hb["hull_computed"], false);
        assert_eq!(j_hb["hull_status"], "refused_unknown_pose");
        assert_eq!(j_hb["degraded_to"], "structure_only");
        assert_eq!(j_hb["guide_blocks_placed"], 0);
        assert!(
            j_hb["message"].as_str().unwrap().contains("正/侧/背/顶"),
            "Refusal message must explicitly explain required ortho views: {}",
            j_hb["message"]
        );
        assert_eq!(j_hb["structure_only"]["view_count"], 2);

        // Single-axis `[front, back]` also refused!
        let r_hull_1axis = handle_capture_camera(
            st.clone(),
            &json!({
                "preset": "visual_hull",
                "views": [
                    { "ref": ref_path.to_string_lossy(), "view": "front" },
                    { "ref": ref_path.to_string_lossy(), "view": "back" }
                ]
            }),
            Some("ref_w1"),
        )
        .await
        .unwrap();
        let j_h1: Value =
            serde_json::from_str(r_hull_1axis["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(j_h1["hull_computed"], false);
        assert_eq!(j_h1["degraded_to"], "structure_only");

        // Calibrated orthographic `[front, right]` succeeds with `images_mode="paths"`!
        let r_hull_ok = handle_capture_camera(
            st.clone(),
            &json!({
                "preset": "visual_hull",
                "target_width": 14,
                "views": [
                    { "ref": ref_path.to_string_lossy(), "view": "front" },
                    { "ref": ref_path.to_string_lossy(), "view": "right" }
                ]
            }),
            Some("ref_w1"),
        )
        .await
        .unwrap();
        let j_hok: Value =
            serde_json::from_str(r_hull_ok["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(j_hok["hull_computed"], true);
        assert_eq!(j_hok["hull_status"], "computed_ortho");
        assert_eq!(j_hok["images_mode"], "paths");

        // 6. Executable RefSpec contract in `audit_craft` + Part/Recipe hash binding!
        let wf = st.workflows.get_or_create(Some("ref_contract_w"), None);
        // Build a matching 5-bay (6 timber columns across X=-10..=10) pitched-roof hall first
        {
            let mut w = wf.world.write();
            let grass = w.palette.get_or_insert("grass_block");
            let stone = w.palette.get_or_insert("stone_bricks");
            let plaster = w.palette.get_or_insert("calcite");
            let log = w.palette.get_or_insert("stripped_spruce_log[axis=y]");
            let roof = w
                .palette
                .get_or_insert("deepslate_tile_stairs[facing=north,half=bottom]");
            w.begin_tx("ground", false);
            for x in -16..=16 {
                for z in -12..=12 {
                    w.set_id(x, 64, z, grass);
                }
            }
            w.commit_tx();

            w.begin_tx("build_hall", false);
            // Floor + walls X=-10..=10 (width 21), Z=-6..=6 (depth 13), wall height 65..=70
            for x in -10..=10 {
                for z in -6..=6 {
                    w.set_id(x, 64, z, stone);
                    if x == -10 || x == 10 || z == -6 || z == 6 {
                        for y in 65..=70 {
                            w.set_id(x, y, z, plaster);
                        }
                    }
                }
            }
            // 6 timber columns on front (z=6) & back (z=-6) at x = -10, -6, -2, 2, 6, 10 -> 5 bays!
            for &cx in &[-10, -6, -2, 2, 6, 10] {
                for y in 65..=70 {
                    w.set_id(cx, y, 6, log);
                    w.set_id(cx, y, -6, log);
                }
            }
            // 1:1 45-degree gable roof rising 6 blocks from z=-6..=6 (y=70..=76)
            for layer in 0..=6 {
                let rz0 = -6 + layer;
                let rz1 = 6 - layer;
                for x in -10..=10 {
                    for z in rz0..=rz1 {
                        if z == rz0 || z == rz1 || layer == 6 {
                            w.set_id(x, 70 + layer, z, roof);
                        }
                    }
                }
            }
            w.commit_tx();
        }
        // 6a. Incomplete refspec (missing datum & pitch) -> RED `REFSPEC_INCOMPLETE`
        let _ = crate::mcp::execute_tool(
            st.clone(),
            "ouranix_inspect_region",
            &json!({
                "world_id": "ref_contract_w",
                "mode": "set_refspec",
                "refspec": {
                    "reference_image": ref_path.to_string_lossy(),
                    "bays": 5
                }
            }),
            Some("ref_contract_w"),
        )
        .await
        .unwrap();
        let aud_inc = crate::weak_mode::run_craft_audit(&wf.world.read(), &json!({})).unwrap();
        let inc_codes: Vec<&str> = aud_inc["blocking_defects"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|d| d["code"].as_str())
            .collect();
        assert!(
            inc_codes.contains(&"REFSPEC_INCOMPLETE"),
            "Incomplete refspec must fail audit: {:?}",
            inc_codes
        );
        assert_eq!(aud_inc["verdict"], "FAIL");

        // 6b. Lock complete 5-bay pitched refspec (ground=64, eave=70, ridge=76, pitch=45 deg)
        let set_ok = crate::mcp::execute_tool(
            st.clone(),
            "ouranix_inspect_region",
            &json!({
                "world_id": "ref_contract_w",
                "mode": "set_refspec",
                "refspec": {
                    "bays": 5,
                    "datum": { "y_ground": 64, "y_eave": 70, "y_ridge": 76 },
                    "pitch": { "roof_pitch_deg": 45.0, "step_recipe": "classic_full_stairs (1:1)" }
                }
            }),
            Some("ref_contract_w"),
        )
        .await
        .unwrap();
        let set_j: Value =
            serde_json::from_str(set_ok["content"][0]["text"].as_str().unwrap()).unwrap();
        let locked_hash = set_j["refspec_sha256"].as_str().unwrap().to_string();
        {
            let mut w = wf.world.write();
            let part = w
                .record_part_from_last_tx("main_hall", "build_structure", "hall")
                .unwrap();
            assert_eq!(
                part.refspec_sha256.as_deref(),
                Some(locked_hash.as_str()),
                "Built part must record active refspec_sha256"
            );
        }

        // Before running visual diff -> bays/datum/pitch match, ONLY `REFSPEC_DIFF_SKIPPED` fails RED!
        let aud_nodiff = crate::weak_mode::run_craft_audit(&wf.world.read(), &json!({})).unwrap();
        assert_eq!(aud_nodiff["refspec_report"]["measured"]["bays"], 5);
        assert_eq!(aud_nodiff["refspec_report"]["checks"]["bays_match"], true);
        assert_eq!(aud_nodiff["refspec_report"]["checks"]["datum_match"], true);
        assert_eq!(aud_nodiff["refspec_report"]["checks"]["pitch_match"], true);
        assert_eq!(
            aud_nodiff["refspec_report"]["checks"]["diff_checked"],
            false
        );
        assert!(
            aud_nodiff["blocking_defects"]
                .as_array()
                .unwrap()
                .iter()
                .any(|d| d["code"] == "REFSPEC_DIFF_SKIPPED"),
            "Skipping visual diff must trigger REFSPEC_DIFF_SKIPPED: {}",
            aud_nodiff["blocking_defects"]
        );

        // Run visual diff (`compare_image`) -> records diff check in refspec + refspec_report.passed == true!
        let diff_res = handle_capture_camera(
            st.clone(),
            &json!({
                "compare_image": ref_path.to_string_lossy(),
                "images": "paths",
                "width": 320,
                "height": 200
            }),
            Some("ref_contract_w"),
        )
        .await
        .unwrap();
        let diff_j: Value =
            serde_json::from_str(diff_res["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(diff_j["refspec_diff_recorded"], true);

        let aud_after = crate::weak_mode::run_craft_audit(&wf.world.read(), &json!({})).unwrap();
        assert_eq!(
            aud_after["refspec_report"]["passed"], true,
            "After diff, matching 5-bay pitched hall must pass refspec contract: {}",
            aud_after["refspec_report"]
        );

        // 6c. Change spec to 9 bays -> MUST turn RED with `REFSPEC_BAYS_MISMATCH`!
        let _ = crate::mcp::execute_tool(
            st.clone(),
            "ouranix_inspect_region",
            &json!({
                "world_id": "ref_contract_w",
                "mode": "set_refspec",
                "refspec": { "bays": 9 }
            }),
            Some("ref_contract_w"),
        )
        .await
        .unwrap();
        let aud_bad_bays = crate::weak_mode::run_craft_audit(&wf.world.read(), &json!({})).unwrap();
        assert_eq!(
            aud_bad_bays["refspec_report"]["checks"]["bays_match"],
            false
        );
        assert!(
            aud_bad_bays["blocking_defects"]
                .as_array()
                .unwrap()
                .iter()
                .any(|d| d["code"] == "REFSPEC_BAYS_MISMATCH"),
            "Mismatched bay count must fail RED: {}",
            aud_bad_bays["blocking_defects"]
        );

        // 6d. `.ouranix` OVZ roundtrip preserves `world.refspec` and `part.refspec_sha256`!
        let ovz = crate::projects::encode_world_ovz(&wf.world.read()).unwrap();
        let mut reloaded = crate::world::World::new_with_auto_mc_jar(&st.assets_dir, false);
        crate::projects::decode_world_ovz(&mut reloaded, &ovz).unwrap();
        assert_eq!(
            reloaded.refspec.as_ref().and_then(|r| r.bays),
            Some(9),
            ".ouranix OVZ roundtrip must preserve RefSpec"
        );
        assert_eq!(
            reloaded.parts["main_hall"].refspec_sha256.as_deref(),
            Some(locked_hash.as_str())
        );

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[tokio::test]
    async fn test_capture_camera_honors_yaw_only_orbital_position() {
        let (st, tmp) = make_test_app_state("mcp_cam_yaw");
        {
            let wf = st.workflows.get_or_create(Some("ut_yaw_cam"), None);
            let mut w = wf.world.write();
            let sb = w.palette.get_or_insert("stone_bricks");
            for x in -6..=6 {
                for y in 64..=72 {
                    for z in -6..=6 {
                        if x == -6 || x == 6 || z == -6 || z == 6 || y == 64 || y == 72 {
                            w.set_id(x, y, z, sb);
                        }
                    }
                }
            }
        }

        let r30 = handle_capture_camera(
            st.clone(),
            &json!({"yaw": 30, "width": 160, "height": 120, "images": "none"}),
            Some("ut_yaw_cam"),
        )
        .await
        .expect("capture yaw=30");
        let r60 = handle_capture_camera(
            st.clone(),
            &json!({"yaw": 60, "width": 160, "height": 120, "images": "none"}),
            Some("ut_yaw_cam"),
        )
        .await
        .expect("capture yaw=60");

        let j30: Value = serde_json::from_str(r30["content"][0]["text"].as_str().unwrap()).unwrap();
        let j60: Value = serde_json::from_str(r60["content"][0]["text"].as_str().unwrap()).unwrap();
        let c30 = j30["cam"].as_array().expect("cam30");
        let c60 = j60["cam"].as_array().expect("cam60");
        let l30 = j30["look_at"].as_array().expect("look30");

        let dx = c60[0].as_f64().unwrap() - c30[0].as_f64().unwrap();
        let dz = c60[2].as_f64().unwrap() - c30[2].as_f64().unwrap();
        let sep = (dx * dx + dz * dz).sqrt();
        assert!(
            sep > 5.0,
            "yaw=30 ({:?}) and yaw=60 ({:?}) MUST produce distinct camera positions (sep={:.2})",
            c30,
            c60,
            sep
        );

        let a30 = (c30[0].as_f64().unwrap() - l30[0].as_f64().unwrap())
            .atan2(c30[2].as_f64().unwrap() - l30[2].as_f64().unwrap())
            .to_degrees();
        let a60 = (c60[0].as_f64().unwrap() - l30[0].as_f64().unwrap())
            .atan2(c60[2].as_f64().unwrap() - l30[2].as_f64().unwrap())
            .to_degrees();
        assert!(
            (a30 - 30.0).abs() < 1.5 && (a60 - 60.0).abs() < 1.5,
            "Expected orbital yaw ~30° and ~60°, got {:.1}° and {:.1}°",
            a30,
            a60
        );

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
