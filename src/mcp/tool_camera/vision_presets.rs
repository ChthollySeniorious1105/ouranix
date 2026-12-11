use super::{
    ImageReturnMode, pack_camera_images_response, parse_user_bounds, parse_views_list,
    parse_views_list_ex, resolve_ref_file,
};
use crate::projects::WorkflowEntry;
use crate::raycast::render_camera_png;
use crate::server::{AppState, broadcast_workflow_dirty};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

pub(super) struct VisionPresetCtx<'a> {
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
    pub images_mode: ImageReturnMode,
    pub explicit_projection_arg: Option<&'a str>,
    pub is_ortho_req: bool,
    pub ortho_scale_opt: Option<f32>,
    pub front_axis: &'a str,
    pub edge_overlay: bool,
    pub semantic_overlay: bool,
    pub auto_match_camera: bool,
    pub overlay_axes: bool,
    pub overlay_grid: bool,
    pub compare_image: Option<PathBuf>,
    pub lib_dir: &'a Path,
}

pub(super) async fn handle_vision_preset(ctx: VisionPresetCtx<'_>) -> Result<Value, String> {
    let VisionPresetCtx {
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
        lib_dir,
    } = ctx;
    let resolve_ref_file = |raw: &str, lbl: &str| resolve_ref_file(&state, lib_dir, raw, lbl);
    let parse_views_list_ex =
        |default_view: &str| parse_views_list_ex(&state, lib_dir, args, default_view);
    let parse_views_list = || parse_views_list(&state, lib_dir, args);
    let parse_user_bounds = || parse_user_bounds(args);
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
                &[&state.exports_dir, &state.workflows.projects_dir, lib_dir],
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

    Err(format!("Unsupported vision preset: {preset}"))
}
