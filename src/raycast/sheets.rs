use super::*;

/// One-shot 2x2 Micro-Architecture Turnaround Contact Sheet:
/// Q1 (Top-Left)     = Front 3/4 (day)
/// Q2 (Top-Right)    = Back 3/4 (day)
/// Q3 (Bottom-Left)  = Side Warm-Glow 3/4 (sunset or custom time_of_day)
/// Q4 (Bottom-Right) = Interior Cutaway Top-Down (clip_y)
pub fn try_render_turnaround_png(
    world: &World,
    bounds: [i32; 6],
    fov_deg: f32,
    width: u32,
    height: u32,
    time_of_day: &str,
    clip_y_opt: Option<i32>,
) -> Result<(Vec<u8>, serde_json::Value), String> {
    let [x0, y0, z0, x1, y1, z1] = [
        bounds[0].min(bounds[3]),
        bounds[1].min(bounds[4]),
        bounds[2].min(bounds[5]),
        bounds[0].max(bounds[3]),
        bounds[1].max(bounds[4]),
        bounds[2].max(bounds[5]),
    ];
    let pw = (width / 2).clamp(240, 960);
    let ph = (height / 2).clamp(160, 540);
    let cx = (x0 + x1) as f32 * 0.5 + 0.5;
    let cy = (y0 + y1) as f32 * 0.48 + 0.5;
    let cz = (z0 + z1) as f32 * 0.5 + 0.5;
    let span = ((x1 - x0 + 1).max(z1 - z0 + 1).max(y1 - y0 + 1) as f32).max(8.0);
    let dist = span * 1.18;
    let max_d = (dist * 3.5 + 128.0).clamp(256.0, 16000.0);
    let cut_y = clip_y_opt.unwrap_or_else(|| {
        let h_span = (y1 - y0).max(1);
        (y0 + ((h_span * 45) / 100).max(2))
            .min(y1.saturating_sub(1))
            .max(y0 + 1)
    });
    let warm_tod = if time_of_day.eq_ignore_ascii_case("day") || time_of_day.is_empty() {
        "sunset"
    } else {
        time_of_day
    };

    let c1 = [cx + dist * 0.86, cy + dist * 0.50, cz + dist * 0.86];
    let c2 = [cx - dist * 0.86, cy + dist * 0.50, cz - dist * 0.86];
    let c3 = [cx - dist * 0.86, cy + dist * 0.42, cz + dist * 0.86];
    let c4 = [cx + 0.4, cut_y as f32 + span * 1.15, cz + 0.9];
    let l_mid = [cx, cy, cz];
    let l_cut = [cx, (y0 as f32 + 1.5).min(cut_y as f32), cz];

    let p1 = render_camera_png(
        world,
        &CameraView::new(c1, l_mid, fov_deg, [pw, ph], max_d, "day", None),
    );
    let p2 = render_camera_png(
        world,
        &CameraView::new(c2, l_mid, fov_deg, [pw, ph], max_d, "day", None),
    );
    let p3 = render_camera_png(
        world,
        &CameraView::new(c3, l_mid, fov_deg, [pw, ph], max_d, warm_tod, None),
    );
    let p4 = render_camera_png(
        world,
        &CameraView::new(c4, l_cut, fov_deg, [pw, ph], max_d, "day", Some(cut_y)),
    );

    let full_w = pw * 2;
    let full_h = ph * 2;
    let mut canvas: ImageBuffer<Rgba<u8>, Vec<u8>> = ImageBuffer::new(full_w, full_h);
    let warm_tag = format!("3 SIDE {}", warm_tod.to_ascii_uppercase());
    let cut_tag = format!("4 CUTAWAY Y<={}", cut_y);
    let panels: [(&Vec<u8>, u32, u32, &str); 4] = [
        (&p1, 0u32, 0u32, "1 FRONT 3/4"),
        (&p2, pw, 0u32, "2 BACK 3/4"),
        (&p3, 0u32, ph, warm_tag.as_str()),
        (&p4, pw, ph, cut_tag.as_str()),
    ];
    for (bytes, ox, oy, tag) in panels {
        if let Ok(im) = crate::io_guard::decode_image_standard(bytes) {
            let mut rgba = im.to_rgba8();
            crate::vision::draw_text_badge(
                &mut rgba,
                [8, 8],
                tag,
                1,
                [254, 240, 138],
                [10, 16, 28],
                0.80,
            );
            for y in 0..ph.min(rgba.height()) {
                for x in 0..pw.min(rgba.width()) {
                    canvas.put_pixel(ox + x, oy + y, *rgba.get_pixel(x, y));
                }
            }
        }
    }
    // Crisp 2px slate divider crosshair between the 4 panels
    let border = Rgba([22u8, 30, 44, 255]);
    for y in 0..full_h {
        canvas.put_pixel(pw.saturating_sub(1), y, border);
        canvas.put_pixel(pw.min(full_w - 1), y, border);
    }
    for x in 0..full_w {
        canvas.put_pixel(x, ph.saturating_sub(1), border);
        canvas.put_pixel(x, ph.min(full_h - 1), border);
    }

    let png = encode_rgba_image_png(&canvas, "render_turnaround_png")?;
    let meta = serde_json::json!({
        "preset": "turnaround",
        "bounds": [x0, y0, z0, x1, y1, z1],
        "clip_y": cut_y,
        "resolution": [full_w, full_h],
        "quadrants": {
            "top_left": "Front 3/4 (day)",
            "top_right": "Back 3/4 (day)",
            "bottom_left": format!("Side 3/4 ({})", warm_tod),
            "bottom_right": format!("Interior Cutaway Top-Down (Y <= {})", cut_y)
        }
    });
    Ok((png, meta))
}

pub fn render_turnaround_png(
    world: &World,
    bounds: [i32; 6],
    fov_deg: f32,
    width: u32,
    height: u32,
    time_of_day: &str,
    clip_y_opt: Option<i32>,
) -> (Vec<u8>, serde_json::Value) {
    match try_render_turnaround_png(
        world,
        bounds,
        fov_deg,
        width,
        height,
        time_of_day,
        clip_y_opt,
    ) {
        Ok(res) => res,
        Err(err) => {
            eprintln!("[Ouranix] {err}");
            (
                Vec::new(),
                serde_json::json!({ "preset": "turnaround", "error": err }),
            )
        }
    }
}

/// One-shot 2x2 Multi-Scale Large-Building Verification Board (`preset="multiscale"`, v1.0.9!):
/// Eliminates the far-silhouette-hides-flat-wall blind spot by rendering 4 synchronized scales:
///   TL = [1] MACRO SILHOUETTE (far 3/4 skyline & figure-ground)
///   TR = [2] FIFTH FACADE TOP (steep aerial roof valleys, courtyards & urban fabric)
///   BL = [3] MESO ELEVATION   (mid-distance Base-Shaft-Crown rhythm & 4..8 block relief)
///   BR = [4] MICRO EYE 1.62M  (street-level human scale anchor & slope grounding close-up)
pub fn try_render_multiscale_png(
    world: &World,
    bounds: [i32; 6],
    fov_deg: f32,
    width: u32,
    height: u32,
    time_of_day: &str,
    quality: &str,
) -> Result<(Vec<u8>, serde_json::Value), String> {
    let [x0, y0, z0, x1, y1, z1] = [
        bounds[0].min(bounds[3]),
        bounds[1].min(bounds[4]),
        bounds[2].min(bounds[5]),
        bounds[0].max(bounds[3]),
        bounds[1].max(bounds[4]),
        bounds[2].max(bounds[5]),
    ];
    let pw = (width / 2).clamp(240, 960);
    let ph = (height / 2).clamp(160, 540);
    let w_span = (x1 - x0 + 1).max(8) as f32;
    let h_span = (y1 - y0 + 1).max(6) as f32;
    let d_span = (z1 - z0 + 1).max(8) as f32;
    let span = w_span.max(d_span).max(h_span);

    let cx = (x0 + x1) as f32 * 0.5 + 0.5;
    let cy = y0 as f32 + h_span * 0.44;
    let cz = (z0 + z1) as f32 * 0.5 + 0.5;

    let macro_dist = (span * 1.38).clamp(36.0, 520.0);
    let meso_dist = (span * 0.68).clamp(20.0, 180.0);
    let micro_dist = (d_span * 0.5 + 14.0).clamp(14.0, 48.0);
    let max_d = (macro_dist * 3.5 + 160.0).clamp(320.0, 16000.0);

    // Panel 1: Macro 3/4 Silhouette (warm golden light or requested time_of_day)
    let c_macro = [
        cx + macro_dist * 0.84,
        cy + macro_dist * 0.44,
        cz + macro_dist * 0.88,
    ];
    let l_macro = [cx, cy, cz];

    // Panel 2: Fifth Facade High Bird's-Eye (daylight clarity)
    let c_top = [cx + span * 0.24, y1 as f32 + span * 1.12, cz + span * 0.48];
    let l_top = [cx, y0 as f32 + h_span * 0.35, cz];

    // Panel 3: Meso Elevation (mid-distance South-East 3/4 to read Base-Shaft-Crown & relief shadows)
    let c_meso = [
        cx + meso_dist * 0.42,
        y0 as f32 + h_span * 0.46,
        cz + meso_dist * 0.96,
    ];
    let l_meso = [cx, y0 as f32 + h_span * 0.48, cz];

    // Panel 4: Micro Street-Level 1.62m Eye-Height facing front portal / slope grounding!
    let micro_cam_x = cx + (w_span * 0.12).min(8.0);
    let micro_cam_z = z1 as f32 + (micro_dist - d_span * 0.5).clamp(10.0, 22.0);
    let ground_front = world.surface_y(
        micro_cam_x.round() as i32,
        micro_cam_z.round() as i32,
        Some(y1),
    );
    let eye_y = if ground_front > world.min_y_limit {
        (ground_front as f32 + 2.62).max(y0 as f32 + 2.62)
    } else {
        y0 as f32 + 2.62
    };
    let c_micro = [micro_cam_x, eye_y, micro_cam_z];
    let l_micro = [cx, (eye_y + (h_span * 0.20).min(10.0)), z1 as f32 - 2.0];

    let settings = if quality.eq_ignore_ascii_case("vanilla") {
        crate::gpu::RenderSettings::vanilla()
    } else if quality.eq_ignore_ascii_case("cinematic") {
        crate::gpu::RenderSettings::cinematic()
    } else {
        crate::gpu::RenderSettings::default()
    };
    let hero_tod = if time_of_day.is_empty() || time_of_day.eq_ignore_ascii_case("day") {
        "sunset"
    } else {
        time_of_day
    };

    let p1 = render_camera_png_ex(
        world,
        &CameraView::new(c_macro, l_macro, fov_deg, [pw, ph], max_d, hero_tod, None),
        &settings,
        None,
    );
    let p2 = render_camera_png_ex(
        world,
        &CameraView::new(c_top, l_top, 46.0, [pw, ph], max_d, "day", None),
        &settings,
        None,
    );
    let p3 = render_camera_png_ex(
        world,
        &CameraView::new(c_meso, l_meso, 44.0, [pw, ph], max_d, "day", None),
        &settings,
        None,
    );
    let p4 = render_camera_png_ex(
        world,
        &CameraView::new(c_micro, l_micro, 52.0, [pw, ph], max_d, hero_tod, None),
        &settings,
        None,
    );

    let full_w = pw * 2;
    let full_h = ph * 2;
    let mut canvas: ImageBuffer<Rgba<u8>, Vec<u8>> = ImageBuffer::new(full_w, full_h);
    let t1 = format!("1 MACRO SILHOUETTE ({}B)", macro_dist.round() as i32);
    let t2 = "2 FIFTH FACADE TOP".to_string();
    let t3 = format!("3 MESO ELEVATION ({}B)", meso_dist.round() as i32);
    let t4 = "4 MICRO EYE 1.62M".to_string();
    let panels: [(&Vec<u8>, u32, u32, &str); 4] = [
        (&p1, 0u32, 0u32, t1.as_str()),
        (&p2, pw, 0u32, t2.as_str()),
        (&p3, 0u32, ph, t3.as_str()),
        (&p4, pw, ph, t4.as_str()),
    ];
    for (bytes, ox, oy, tag) in panels {
        if let Ok(im) = crate::io_guard::decode_image_standard(bytes) {
            let mut rgba = im.to_rgba8();
            crate::vision::draw_text_badge(
                &mut rgba,
                [8, 8],
                tag,
                1,
                [167, 243, 208],
                [10, 16, 28],
                0.82,
            );
            for y in 0..ph.min(rgba.height()) {
                for x in 0..pw.min(rgba.width()) {
                    canvas.put_pixel(ox + x, oy + y, *rgba.get_pixel(x, y));
                }
            }
        }
    }
    let border = Rgba([22u8, 30, 44, 255]);
    for y in 0..full_h {
        canvas.put_pixel(pw.saturating_sub(1), y, border);
        canvas.put_pixel(pw.min(full_w - 1), y, border);
    }
    for x in 0..full_w {
        canvas.put_pixel(x, ph.saturating_sub(1), border);
        canvas.put_pixel(x, ph.min(full_h - 1), border);
    }

    let png = encode_rgba_image_png(&canvas, "render_multiscale_png")?;
    let meta = serde_json::json!({
        "preset": "multiscale",
        "quality": quality,
        "bounds": [x0, y0, z0, x1, y1, z1],
        "resolution": [full_w, full_h],
        "scales": {
            "top_left": { "label": "Macro Silhouette", "cam": c_macro, "look_at": l_macro, "dist": macro_dist.round() },
            "top_right": { "label": "Fifth Facade Top", "cam": c_top, "look_at": l_top },
            "bottom_left": { "label": "Meso Elevation", "cam": c_meso, "look_at": l_meso, "dist": meso_dist.round() },
            "bottom_right": { "label": "Micro Eye 1.62m", "cam": c_micro, "look_at": l_micro }
        }
    });
    Ok((png, meta))
}

pub fn render_multiscale_png(
    world: &World,
    bounds: [i32; 6],
    fov_deg: f32,
    width: u32,
    height: u32,
    time_of_day: &str,
    quality: &str,
) -> (Vec<u8>, serde_json::Value) {
    match try_render_multiscale_png(world, bounds, fov_deg, width, height, time_of_day, quality) {
        Ok(res) => res,
        Err(err) => {
            eprintln!("[Ouranix] {err}");
            (
                Vec::new(),
                serde_json::json!({ "preset": "multiscale", "error": err }),
            )
        }
    }
}

/// One-shot 2x2 High-Detail Close-Up Inspection Sheet (tight FOV 38 deg) targeting 4 micro-architecture zones:
///   TL = Front Entrance & Base | TR = Roofline, Eaves & Gable
///   BL = Corner Relief & Side Trim | BR = Back Facade & Yard Transition
pub fn try_render_closeups_png(
    world: &World,
    bounds: [i32; 6],
    width: u32,
    height: u32,
    time_of_day: &str,
    overlay_axes: bool,
    overlay_grid: bool,
) -> Result<(Vec<u8>, serde_json::Value), String> {
    let pw = (width / 2).clamp(240, 960);
    let ph = (height / 2).clamp(160, 540);
    let [x0, y0, z0, x1, y1, z1] = [
        bounds[0].min(bounds[3]),
        bounds[1].min(bounds[4]),
        bounds[2].min(bounds[5]),
        bounds[0].max(bounds[3]),
        bounds[1].max(bounds[4]),
        bounds[2].max(bounds[5]),
    ];
    let cx = (x0 + x1) as f32 * 0.5 + 0.5;
    let cz = (z0 + z1) as f32 * 0.5 + 0.5;
    let sx = (x1 - x0 + 1).max(4) as f32;
    let sy = (y1 - y0 + 1).max(4) as f32;
    let sz = (z1 - z0 + 1).max(4) as f32;
    let h_span = sx.max(sz);
    let d_close = (h_span * 0.72 + sy * 0.25).max(7.0);
    let max_d = (d_close * 4.0 + 96.0).clamp(256.0, 16000.0);
    let tight_fov = 38.0f32;

    let y_low = y0 as f32 + (sy * 0.24).max(1.2);
    let y_mid = y0 as f32 + sy * 0.50;
    let y_hi = y0 as f32 + (sy * 0.78).min(sy - 0.5);

    // 4 tight micro-detail cameras around the structure
    let shots: [([f32; 3], [f32; 3], &str, &str); 4] = [
        // 1. Front Entrance & Foundation Base (+Z front looking slightly down at doorway & steps)
        (
            [
                cx + sx * 0.16,
                y_low + d_close * 0.22,
                z1 as f32 + d_close * 0.85,
            ],
            [cx, y_low, cz + sz * 0.25],
            "1 ENTRANCE & BASE",
            "Front Entrance & Foundation Close-Up",
        ),
        // 2. Roofline, Eaves, Gable & Chimney (+X/+Z upper oblique)
        (
            [
                x1 as f32 + d_close * 0.62,
                y_hi + d_close * 0.30,
                z1 as f32 + d_close * 0.62,
            ],
            [cx, y_hi, cz],
            "2 ROOFLINE & EAVES",
            "Roofline, Overhang & Chimney Close-Up",
        ),
        // 3. Corner Relief, Shutters & Side Facade (-X/+Z grazing angle)
        (
            [
                x0 as f32 - d_close * 0.70,
                y_mid + d_close * 0.16,
                z1 as f32 + d_close * 0.52,
            ],
            [cx - sx * 0.15, y_mid, cz],
            "3 CORNER RELIEF",
            "Corner Wall Relief & Side Trim Close-Up",
        ),
        // 4. Back Facade & Yard Edge (-X/-Z rear)
        (
            [
                x0 as f32 - d_close * 0.55,
                y_mid + d_close * 0.28,
                z0 as f32 - d_close * 0.78,
            ],
            [cx, y_mid, cz - sz * 0.15],
            "4 BACK & YARD",
            "Back Facade & Perimeter Yard Close-Up",
        ),
    ];

    let full_w = pw * 2;
    let full_h = ph * 2;
    let mut canvas: ImageBuffer<Rgba<u8>, Vec<u8>> = ImageBuffer::new(full_w, full_h);
    let offsets = [(0u32, 0u32), (pw, 0u32), (0u32, ph), (pw, ph)];

    for (idx, ((cam, look, tag, _), &(ox, oy))) in shots.iter().zip(offsets.iter()).enumerate() {
        let png = render_camera_png(
            world,
            &CameraView::new(*cam, *look, tight_fov, [pw, ph], max_d, time_of_day, None),
        );
        if let Ok(im) = crate::io_guard::decode_image_standard(&png) {
            let mut rgba = im.to_rgba8();
            if overlay_grid {
                crate::vision::overlay_a1_c3_grid(&mut rgba, false);
            }
            if overlay_axes {
                let b_arg = if idx == 0 {
                    Some([x0, y0, z0, x1, y1, z1])
                } else {
                    None
                };
                crate::vision::overlay_camera_axes_hud(&mut rgba, *cam, *look, b_arg, None);
            }
            crate::vision::draw_text_badge(
                &mut rgba,
                [8, 8],
                tag,
                1,
                [254, 240, 138],
                [10, 16, 28],
                0.82,
            );
            for y in 0..ph.min(rgba.height()) {
                for x in 0..pw.min(rgba.width()) {
                    canvas.put_pixel(ox + x, oy + y, *rgba.get_pixel(x, y));
                }
            }
        }
    }

    let border = Rgba([22u8, 30, 44, 255]);
    for y in 0..full_h {
        canvas.put_pixel(pw.saturating_sub(1), y, border);
        canvas.put_pixel(pw.min(full_w - 1), y, border);
    }
    for x in 0..full_w {
        canvas.put_pixel(x, ph.saturating_sub(1), border);
        canvas.put_pixel(x, ph.min(full_h - 1), border);
    }

    let png = encode_rgba_image_png(&canvas, "render_closeups_png")?;
    let meta = serde_json::json!({
        "preset": "closeups",
        "bounds": [x0, y0, z0, x1, y1, z1],
        "resolution": [full_w, full_h],
        "quadrants": {
            "top_left": shots[0].3,
            "top_right": shots[1].3,
            "bottom_left": shots[2].3,
            "bottom_right": shots[3].3
        }
    });
    Ok((png, meta))
}

pub fn render_closeups_png(
    world: &World,
    bounds: [i32; 6],
    width: u32,
    height: u32,
    time_of_day: &str,
    overlay_axes: bool,
    overlay_grid: bool,
) -> (Vec<u8>, serde_json::Value) {
    match try_render_closeups_png(
        world,
        bounds,
        width,
        height,
        time_of_day,
        overlay_axes,
        overlay_grid,
    ) {
        Ok(res) => res,
        Err(err) => {
            eprintln!("[Ouranix] {err}");
            (
                Vec::new(),
                serde_json::json!({ "preset": "closeups", "error": err }),
            )
        }
    }
}

/// Compute exact `(cam, look_at, fov_or_neg_ortho_half_h, max_dist)` for a named architectural view
/// (`front`, `back`, `left`, `right`, `front_left`, `front_right`, `back_left`, `back_right`, `top`)
/// oriented cleanly relative to `front_axis` (`"+z"`, `"+x"`, `"-z"`, `"-x"`).
pub fn camera_for_named_view(
    bounds: [i32; 6],
    view: &str,
    front_axis: &str,
    is_ortho: bool,
    fov_deg: f32,
    aspect: f32,
) -> ([f32; 3], [f32; 3], f32, f32) {
    let [x0, y0, z0, x1, y1, z1] = [
        bounds[0].min(bounds[3]),
        bounds[1].min(bounds[4]),
        bounds[2].min(bounds[5]),
        bounds[0].max(bounds[3]),
        bounds[1].max(bounds[4]),
        bounds[2].max(bounds[5]),
    ];
    let cx = (x0 + x1) as f32 * 0.5 + 0.5;
    let cy = (y0 + y1) as f32 * 0.5 + 0.5;
    let cz = (z0 + z1) as f32 * 0.5 + 0.5;
    let sx = (x1 - x0 + 1).max(4) as f32;
    let sy = (y1 - y0 + 1).max(4) as f32;
    let sz = (z1 - z0 + 1).max(4) as f32;

    // Outward horizontal unit vectors (front_out, right_out) when standing in front looking at the building
    let (fx, fz, rx, rz) = match front_axis.trim().to_ascii_lowercase().as_str() {
        "+x" | "x" | "east" => (1.0f32, 0.0f32, 0.0f32, -1.0f32),
        "-z" | "north" => (0.0, -1.0, -1.0, 0.0),
        "-x" | "west" => (-1.0, 0.0, 0.0, 1.0),
        _ => (0.0, 1.0, 1.0, 0.0), // "+z" / South default
    };

    let v = view.trim().to_ascii_lowercase();
    // Ground-anchored human eye-level hero perspectives (natural street/garden camera looking slightly upward)
    if !is_ortho
        && matches!(
            v.as_str(),
            "eye_level"
                | "street_level"
                | "pedestrian"
                | "hero_low"
                | "eye_level_left"
                | "hero_low_left"
        )
    {
        let side_sign = if v.ends_with("_left") {
            -1.0f32
        } else {
            1.0f32
        };
        let hx = fx * 0.84 + rx * (0.54 * side_sign);
        let hz = fz * 0.84 + rz * (0.54 * side_sign);
        let hl = hx.hypot(hz).max(1e-5);
        let (ux, uz) = (hx / hl, hz / hl);
        let horiz_span = sx.max(sz);
        let half_rad = (fov_deg.clamp(24.0, 90.0).to_radians() * 0.5)
            .tan()
            .max(0.18);
        let dist = ((horiz_span.max(sy * 0.95) * 0.64) / half_rad).max(horiz_span * 0.95 + 6.0);
        let cam_y = y0 as f32 + (sy * 0.14).clamp(1.8, 4.5);
        let look_y = y0 as f32 + (sy * 0.44).max(3.5);
        let cam = [cx + ux * dist, cam_y, cz + uz * dist];
        let look = [cx, look_y, cz];
        let max_d = (dist + sx.max(sy).max(sz) * 2.5 + 96.0).clamp(256.0, 16000.0);
        return (cam, look, fov_deg.clamp(24.0, 90.0), max_d);
    }

    let (dx, dy, dz) = match v.as_str() {
        "back" => (-fx, 0.0, -fz),
        "right" | "side" => (rx, 0.0, rz),
        "left" => (-rx, 0.0, -rz),
        "front_right" | "3/4" | "front_34" => (fx * 0.78 + rx * 0.62, 0.30, fz * 0.78 + rz * 0.62),
        "front_left" => (fx * 0.78 - rx * 0.62, 0.30, fz * 0.78 - rz * 0.62),
        "back_right" => (-fx * 0.78 + rx * 0.62, 0.30, -fz * 0.78 + rz * 0.62),
        "back_left" => (-fx * 0.78 - rx * 0.62, 0.30, -fz * 0.78 - rz * 0.62),
        "top" | "plan" => (0.01, 1.0, 0.02),
        _ => (fx, 0.0, fz), // "front"
    };
    let dl = (dx * dx + dy * dy + dz * dz).sqrt().max(1e-5);
    let (ux, uy, uz) = (dx / dl, dy / dl, dz / dl);

    // Project bounding box extents onto camera right/up to frame tightly (~82% fill!)
    let span_max = sx.max(sy).max(sz);
    let dist = if is_ortho {
        span_max * 2.2 + 24.0
    } else {
        let half_rad = (fov_deg.clamp(18.0, 90.0).to_radians() * 0.5)
            .tan()
            .max(0.15);
        ((span_max * 0.68) / half_rad).max(span_max * 1.15)
    };
    let cam = [cx + ux * dist, cy + uy * dist, cz + uz * dist];
    let look = [cx, cy, cz];
    let max_d = (dist + span_max * 2.5 + 96.0).clamp(256.0, 16000.0);

    let fov_param = if is_ortho {
        let horiz_span =
            (sx * rx.abs().max(fx.abs()) + sz * rz.abs().max(fz.abs())).min(sx.hypot(sz));
        let eff_w = if v == "front" || v == "back" {
            if fx.abs() > 0.5 { sz } else { sx }
        } else if v == "left" || v == "right" || v == "side" {
            if fx.abs() > 0.5 { sx } else { sz }
        } else if v == "top" || v == "plan" {
            sx.max(sz)
        } else {
            horiz_span * 0.92
        };
        let eff_h = if v == "top" || v == "plan" {
            sx.max(sz)
        } else {
            sy * 1.05 + (uy.abs() * span_max * 0.45)
        };
        let oh = (eff_h * 0.62)
            .max((eff_w * 0.62) / aspect.max(0.5))
            .max(3.0);
        -oh
    } else {
        fov_deg
    };
    (cam, look, fov_param, max_d)
}

pub struct OrthoElevationOpts<'a> {
    pub front_axis: &'a str,
    pub width: u32,
    pub height: u32,
    pub time_of_day: &'a str,
    pub overlay_grid: bool,
    pub overlay_axes: bool,
}

/// One-shot 2x2 True Orthographic Architectural Elevations Sheet (ZERO perspective distortion!):
///   TL = Front Ortho | TR = Right Ortho
///   BL = Back Ortho  | BR = Left Ortho (or Top Plan when `include_top=true`)
pub fn try_render_ortho_elevations_png(
    world: &World,
    bounds: [i32; 6],
    opts: &OrthoElevationOpts<'_>,
) -> Result<(Vec<u8>, serde_json::Value), String> {
    let OrthoElevationOpts {
        front_axis,
        width,
        height,
        time_of_day,
        overlay_grid,
        overlay_axes,
    } = *opts;
    let pw = (width / 2).clamp(240, 960);
    let ph = (height / 2).clamp(160, 540);
    let aspect = pw as f32 / ph as f32;
    let [x0, y0, z0, x1, y1, z1] = [
        bounds[0].min(bounds[3]),
        bounds[1].min(bounds[4]),
        bounds[2].min(bounds[5]),
        bounds[0].max(bounds[3]),
        bounds[1].max(bounds[4]),
        bounds[2].max(bounds[5]),
    ];
    let norm_b = [x0, y0, z0, x1, y1, z1];
    let specs: [(&str, &str, u32, u32); 4] = [
        ("front", "1 FRONT ORTHO", 0, 0),
        ("right", "2 RIGHT ORTHO", pw, 0),
        ("back", "3 BACK ORTHO", 0, ph),
        ("left", "4 LEFT ORTHO", pw, ph),
    ];

    let full_w = pw * 2;
    let full_h = ph * 2;
    let mut canvas: ImageBuffer<Rgba<u8>, Vec<u8>> = ImageBuffer::new(full_w, full_h);
    for (idx, &(vname, tag, ox, oy)) in specs.iter().enumerate() {
        let (cam, look, neg_oh, max_d) =
            camera_for_named_view(norm_b, vname, front_axis, true, 45.0, aspect);
        let png = render_camera_png(
            world,
            &CameraView::new(cam, look, neg_oh, [pw, ph], max_d, time_of_day, None),
        );
        if let Ok(im) = crate::io_guard::decode_image_standard(&png) {
            let mut rgba = im.to_rgba8();
            if overlay_grid {
                crate::vision::overlay_a1_c3_grid(&mut rgba, true);
            }
            if overlay_axes {
                let b_arg = if idx == 0 { Some(norm_b) } else { None };
                crate::vision::overlay_camera_axes_hud(&mut rgba, cam, look, b_arg, None);
            }
            crate::vision::draw_text_badge(
                &mut rgba,
                [8, 8],
                tag,
                1,
                [125, 245, 255],
                [10, 16, 28],
                0.84,
            );
            for y in 0..ph.min(rgba.height()) {
                for x in 0..pw.min(rgba.width()) {
                    canvas.put_pixel(ox + x, oy + y, *rgba.get_pixel(x, y));
                }
            }
        }
    }

    let border = Rgba([22u8, 30, 44, 255]);
    for y in 0..full_h {
        canvas.put_pixel(pw.saturating_sub(1), y, border);
        canvas.put_pixel(pw.min(full_w - 1), y, border);
    }
    for x in 0..full_w {
        canvas.put_pixel(x, ph.saturating_sub(1), border);
        canvas.put_pixel(x, ph.min(full_h - 1), border);
    }

    let png = encode_rgba_image_png(&canvas, "render_ortho_elevations_png")?;
    let meta = serde_json::json!({
        "preset": "ortho_elevations",
        "projection": "ortho",
        "front_axis": front_axis,
        "bounds": norm_b,
        "dimensions_whd": [x1 - x0 + 1, y1 - y0 + 1, z1 - z0 + 1],
        "resolution": [full_w, full_h],
        "quadrants": {
            "top_left": "Front Elevation (True Ortho)",
            "top_right": "Right Elevation (True Ortho)",
            "bottom_left": "Back Elevation (True Ortho)",
            "bottom_right": "Left Elevation (True Ortho)"
        }
    });
    Ok((png, meta))
}

pub fn render_ortho_elevations_png(
    world: &World,
    bounds: [i32; 6],
    opts: &OrthoElevationOpts<'_>,
) -> (Vec<u8>, serde_json::Value) {
    match try_render_ortho_elevations_png(world, bounds, opts) {
        Ok(res) => res,
        Err(err) => {
            eprintln!("[Ouranix] {err}");
            (
                Vec::new(),
                serde_json::json!({ "preset": "ortho_elevations", "error": err }),
            )
        }
    }
}
