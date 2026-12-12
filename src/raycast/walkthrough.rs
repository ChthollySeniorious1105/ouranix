use super::*;
use image::{ImageBuffer, Rgba};
use serde_json::{Value, json};

/// Check if `(x, y, z)` is clear open air (or non-blocking thin groundcover) suitable for a camera eye.
#[inline]
fn is_cam_voxel_clear(world: &World, x: i32, y: i32, z: i32) -> bool {
    let id = world.get_id(x, y, z);
    if id == 0 {
        return true;
    }
    let vis = world.palette.vis(id);
    matches!(
        vis.shape,
        BlockShape::Carpet
            | BlockShape::CrossPlant
            | BlockShape::PressurePlate
            | BlockShape::Button { .. }
    )
}

/// Check that the camera position and the first `1.8` blocks along the view ray are free of solid/leaf occlusion.
fn is_view_ray_clear(world: &World, cam: [f32; 3], look: [f32; 3]) -> bool {
    let dx = look[0] - cam[0];
    let dy = look[1] - cam[1];
    let dz = look[2] - cam[2];
    let len = (dx * dx + dy * dy + dz * dz).sqrt().max(1e-4);
    let ux = dx / len;
    let uy = dy / len;
    let uz = dz / len;
    for step in 0..=4 {
        let t = (step as f32) * 0.45;
        if t >= len * 0.8 {
            break;
        }
        let px = (cam[0] + ux * t).floor() as i32;
        let py = (cam[1] + uy * t).floor() as i32;
        let pz = (cam[2] + uz * t).floor() as i32;
        if !is_cam_voxel_clear(world, px, py, pz) {
            return false;
        }
    }
    true
}

/// Find a walkable ground Y near `(wx, wz)` within `[y_min..=y_max]` (solid top with >= 2 blocks clear headroom).
fn find_walkable_ground_y(world: &World, wx: i32, wz: i32, y_min: i32, y_max: i32) -> Option<i32> {
    for y in (y_min..=y_max).rev() {
        let id = world.get_id(wx, y, wz);
        if id == 0 {
            continue;
        }
        let vis = world.palette.vis(id);
        if vis.is_water || vis.base_name.ends_with("_leaves") || vis.base_name == "bamboo" {
            continue;
        }
        if (vis.is_full_cube
            || matches!(
                vis.shape,
                BlockShape::SlabBottom | BlockShape::SlabTop | BlockShape::Stair { .. }
            ))
            && is_cam_voxel_clear(world, wx, y + 1, wz)
            && is_cam_voxel_clear(world, wx, y + 2, wz)
        {
            return Some(y);
        }
    }
    None
}

/// Nudge a preferred 1.62m eye camera slightly if blocked by foliage/pillars so the lens never sits inside a voxel.
fn resolve_clear_eye_cam(world: &World, pref: [f32; 3], look: [f32; 3], y_min: i32) -> [f32; 3] {
    if is_view_ray_clear(world, pref, look) {
        return pref;
    }
    let offsets: [[f32; 3]; 14] = [
        [0.0, 0.8, 0.0],
        [0.0, 1.5, 0.0],
        [1.5, 0.0, 0.0],
        [-1.5, 0.0, 0.0],
        [0.0, 0.0, 1.5],
        [0.0, 0.0, -1.5],
        [2.0, 0.6, 2.0],
        [-2.0, 0.6, 2.0],
        [2.0, 0.6, -2.0],
        [-2.0, 0.6, -2.0],
        [3.2, 1.2, 0.0],
        [-3.2, 1.2, 0.0],
        [0.0, 1.2, 3.2],
        [0.0, 1.2, -3.2],
    ];
    for off in offsets {
        let cand = [
            pref[0] + off[0],
            (pref[1] + off[1]).max(y_min as f32 + 1.62),
            pref[2] + off[2],
        ];
        if is_view_ray_clear(world, cand, look) {
            return cand;
        }
    }
    // Final fallback: step slightly backward away from target
    let dx = pref[0] - look[0];
    let dz = pref[2] - look[2];
    let d = (dx * dx + dz * dz).sqrt().max(1.0);
    [
        pref[0] + (dx / d) * 3.5,
        pref[1] + 1.4,
        pref[2] + (dz / d) * 3.5,
    ]
}

/// Convert `front_axis` (`+z` | `-z` | `+x` | `-x`) into outward unit `(fx, fz)` vector.
fn front_axis_dir(front_axis: &str) -> (f32, f32) {
    match front_axis.trim().to_ascii_lowercase().as_str() {
        "-z" | "north" | "n" => (0.0, -1.0),
        "+x" | "x" | "east" | "e" => (1.0, 0.0),
        "-x" | "west" | "w" => (-1.0, 0.0),
        _ => (0.0, 1.0),
    }
}

/// Search inside `bounds` for a real walkable roofed interior voxel `(x, floor_y, z)` (with solid ceiling overhead).
fn find_interior_lookback_point(world: &World, bounds: [i32; 6]) -> Option<[f32; 3]> {
    let [x0, y0, z0, x1, y1, z1] = bounds;
    let cx = (x0 + x1) / 2;
    let cz = (z0 + z1) / 2;
    let step_x = ((x1 - x0) / 14).max(1);
    let step_z = ((z1 - z0) / 14).max(1);

    let mut best: Option<(i32, [f32; 3])> = None;
    let mut x = x0 + 2;
    while x <= x1 - 2 {
        let mut z = z0 + 2;
        while z <= z1 - 2 {
            // Check from low floor upward for a walkable floor under an opaque roof
            for y in y0..=(y1.saturating_sub(3)) {
                let fid = world.get_id(x, y, z);
                if fid == 0 {
                    continue;
                }
                let fvis = world.palette.vis(fid);
                if !fvis.is_full_cube && !matches!(fvis.shape, BlockShape::SlabTop) {
                    continue;
                }
                if !is_cam_voxel_clear(world, x, y + 1, z)
                    || !is_cam_voxel_clear(world, x, y + 2, z)
                {
                    continue;
                }
                // Check for solid roof/ceiling within y+3..=y1
                let mut has_roof = false;
                for ry in (y + 3)..=y1 {
                    let rid = world.get_id(x, ry, z);
                    if rid != 0 {
                        let rvis = world.palette.vis(rid);
                        if !rvis.is_water && !rvis.base_name.ends_with("_leaves") {
                            has_roof = true;
                            break;
                        }
                    }
                }
                if has_roof {
                    // Prefer central ground-level rooms with horizontal breathing room
                    let mut open_nbs = 0i32;
                    for (dx, dz) in [
                        (1, 0),
                        (-1, 0),
                        (0, 1),
                        (0, -1),
                        (2, 0),
                        (-2, 0),
                        (0, 2),
                        (0, -2),
                    ] {
                        if is_cam_voxel_clear(world, x + dx, y + 2, z + dz) {
                            open_nbs += 1;
                        }
                    }
                    let dist_pen = ((x - cx).abs() + (z - cz).abs()) / 3;
                    let score = open_nbs * 6 - dist_pen - (y - y0);
                    if best.is_none_or(|(bs, _)| score > bs) {
                        best = Some((score, [x as f32 + 0.5, y as f32 + 1.62, z as f32 + 0.5]));
                    }
                    break;
                }
            }
            z += step_z;
        }
        x += step_x;
    }
    best.map(|(_, p)| p)
}

fn render_panel_with_quality(world: &World, view: &CameraView<'_>, quality: &str) -> Vec<u8> {
    let settings = match quality.trim().to_ascii_lowercase().as_str() {
        "vanilla" | "mc_vanilla" | "classic" => crate::gpu::RenderSettings::vanilla(),
        "cinematic" => crate::gpu::RenderSettings::cinematic(),
        _ => crate::gpu::RenderSettings::standard(),
    };
    render_camera_png_ex(world, view, &settings, None)
}

/// P1-2A: `preset="walkthrough_3pt"` — 1x3 horizontal 1.62m player-eye walkthrough sheet:
///   [1] ARRIVAL / ENTRANCE (1.62m)
///   [2] TURN / CORNER TRANSITION (1.62m)
///   [3] INTERIOR / LOOKBACK (1.62m)
#[allow(clippy::too_many_arguments)]
pub fn try_render_walkthrough_3pt_png(
    world: &World,
    bounds: [i32; 6],
    front_axis: &str,
    walk_start: Option<[f32; 3]>,
    width: u32,
    height: u32,
    time_of_day: &str,
    quality: &str,
) -> Result<(Vec<u8>, Value), String> {
    let [x0, y0, z0, x1, y1, z1] = [
        bounds[0].min(bounds[3]),
        bounds[1].min(bounds[4]),
        bounds[2].min(bounds[5]),
        bounds[0].max(bounds[3]),
        bounds[1].max(bounds[4]),
        bounds[2].max(bounds[5]),
    ];
    let pw = (width / 3).clamp(260, 640);
    let ph = height.clamp(240, 640);
    let cx = (x0 + x1) as f32 * 0.5 + 0.5;
    let cz = (z0 + z1) as f32 * 0.5 + 0.5;
    let span_x = (x1 - x0 + 1).max(4) as f32;
    let span_z = (z1 - z0 + 1).max(4) as f32;
    let span_h = (y1 - y0 + 1).max(4) as f32;
    let (fx, fz) = front_axis_dir(front_axis);
    // Right-hand tangent perpendicular to front_axis
    let (rx, rz) = (-fz, fx);

    let half_front = if fx.abs() > 0.5 {
        span_x * 0.5
    } else {
        span_z * 0.5
    };
    let half_side = if fx.abs() > 0.5 {
        span_z * 0.5
    } else {
        span_x * 0.5
    };

    // Determine representative ground Y near front approach
    let probe_x = (cx + fx * (half_front + 3.0)).round() as i32;
    let probe_z = (cz + fz * (half_front + 3.0)).round() as i32;
    let ground_y = find_walkable_ground_y(world, probe_x, probe_z, y0, y1)
        .or_else(|| find_walkable_ground_y(world, cx.round() as i32, cz.round() as i32, y0, y1))
        .unwrap_or(y0);
    let eye_y = ground_y as f32 + 1.62;
    let focal_y = (ground_y as f32 + (span_h * 0.28).clamp(2.2, 7.5)).min(y1 as f32);

    // Shot 1: Arrival / Entrance at 1.62m eye height
    let approach_dist = (half_front * 0.55).clamp(5.0, 14.0);
    let pref1 = walk_start.unwrap_or([
        cx + fx * (half_front + approach_dist),
        eye_y,
        cz + fz * (half_front + approach_dist),
    ]);
    let look1 = [cx, focal_y, cz];
    let cam1 = resolve_clear_eye_cam(world, pref1, look1, y0);

    // Shot 2: Oblique Turn / Corner Transition at 1.62m eye height
    let corner_dist = (half_front.max(half_side) * 0.42).clamp(4.0, 11.0);
    let pref2 = [
        cx + fx * (half_front + corner_dist * 0.68) + rx * (half_side + corner_dist * 0.72),
        eye_y + 0.35,
        cz + fz * (half_front + corner_dist * 0.68) + rz * (half_side + corner_dist * 0.72),
    ];
    let look2 = [
        cx + rx * (half_side * 0.25),
        focal_y,
        cz + rz * (half_side * 0.25),
    ];
    let cam2 = resolve_clear_eye_cam(world, pref2, look2, y0);

    // Shot 3: Interior / Courtyard Lookback at 1.62m eye height looking back toward entrance/front!
    let (cam3, look3, shot3_kind) =
        if let Some(int_pt) = find_interior_lookback_point(world, [x0, y0, z0, x1, y1, z1]) {
            let back_target = [
                int_pt[0] + fx * (half_front * 0.75).max(5.0),
                int_pt[1] + 0.25,
                int_pt[2] + fz * (half_front * 0.75).max(5.0),
            ];
            (
                resolve_clear_eye_cam(world, int_pt, back_target, y0),
                back_target,
                "interior_lookback",
            )
        } else {
            // Open courtyard/garden fallback: look back from inner core toward arrival threshold
            let core_y = find_walkable_ground_y(
                world,
                (cx - fx * (half_front * 0.25)).round() as i32,
                (cz - fz * (half_front * 0.25)).round() as i32,
                y0,
                y1,
            )
            .unwrap_or(ground_y);
            let pref3 = [
                cx - fx * (half_front * 0.28) - rx * (half_side * 0.15),
                core_y as f32 + 1.62,
                cz - fz * (half_front * 0.28) - rz * (half_side * 0.15),
            ];
            let lk3 = [
                cx + fx * (half_front * 0.65),
                core_y as f32 + 2.4,
                cz + fz * (half_front * 0.65),
            ];
            (
                resolve_clear_eye_cam(world, pref3, lk3, y0),
                lk3,
                "courtyard_lookback",
            )
        };

    let max_d = (span_x.max(span_z).max(span_h) * 3.5 + 96.0).clamp(192.0, 8192.0);
    let p1 = render_panel_with_quality(
        world,
        &CameraView::new(cam1, look1, 68.0, [pw, ph], max_d, time_of_day, None),
        quality,
    );
    let p2 = render_panel_with_quality(
        world,
        &CameraView::new(cam2, look2, 68.0, [pw, ph], max_d, time_of_day, None),
        quality,
    );
    let p3 = render_panel_with_quality(
        world,
        &CameraView::new(cam3, look3, 74.0, [pw, ph], max_d, time_of_day, None),
        quality,
    );

    let full_w = pw * 3;
    let mut canvas: ImageBuffer<Rgba<u8>, Vec<u8>> = ImageBuffer::new(full_w, ph);
    let tag3 = if shot3_kind == "interior_lookback" {
        "3 INTERIOR LOOKBACK 1.62M"
    } else {
        "3 COURTYARD LOOKBACK 1.62M"
    };
    let panels = [
        (&p1, 0u32, "1 ARRIVAL / ENTRANCE 1.62M"),
        (&p2, pw, "2 TURN / CORNER 1.62M"),
        (&p3, pw * 2, tag3),
    ];
    for (bytes, ox, tag) in panels {
        if let Ok(im) = crate::io_guard::decode_image_standard(bytes) {
            let mut rgba = im.to_rgba8();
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
                    canvas.put_pixel(ox + x, y, *rgba.get_pixel(x, y));
                }
            }
        }
    }
    let border = Rgba([22u8, 30, 44, 255]);
    for sep in [pw, pw * 2] {
        for y in 0..ph {
            canvas.put_pixel(sep.saturating_sub(1), y, border);
            canvas.put_pixel(sep.min(full_w - 1), y, border);
        }
    }

    let png = encode_rgba_image_png(&canvas, "render_walkthrough_3pt_png")?;
    let meta = json!({
        "preset": "walkthrough_3pt",
        "eye_height_m": 1.62,
        "bounds": [x0, y0, z0, x1, y1, z1],
        "front_axis": front_axis,
        "quality": quality,
        "resolution": [full_w, ph],
        "shots": [
            { "panel": 1, "role": "arrival_entrance", "cam": cam1, "look_at": look1 },
            { "panel": 2, "role": "turn_corner", "cam": cam2, "look_at": look2 },
            { "panel": 3, "role": shot3_kind, "cam": cam3, "look_at": look3 }
        ]
    });
    Ok((png, meta))
}

/// P1-2B: `preset="bay_corner_sample"` — 1x2 side-by-side single-bay + exterior-corner inspection board
/// for prototyping wall relief, lintel/sill joints, masonry coursing, and eave corner miters before tiling.
pub fn try_render_bay_corner_sample_png(
    world: &World,
    bounds: [i32; 6],
    front_axis: &str,
    width: u32,
    height: u32,
    time_of_day: &str,
    quality: &str,
) -> Result<(Vec<u8>, Value), String> {
    let [x0, y0, z0, x1, y1, z1] = [
        bounds[0].min(bounds[3]),
        bounds[1].min(bounds[4]),
        bounds[2].min(bounds[5]),
        bounds[0].max(bounds[3]),
        bounds[1].max(bounds[4]),
        bounds[2].max(bounds[5]),
    ];
    let pw = (width / 2).clamp(320, 800);
    let ph = height.clamp(300, 800);
    let cx = (x0 + x1) as f32 * 0.5 + 0.5;
    let cz = (z0 + z1) as f32 * 0.5 + 0.5;
    let span_x = (x1 - x0 + 1).max(4) as f32;
    let span_z = (z1 - z0 + 1).max(4) as f32;
    let span_h = (y1 - y0 + 1).max(4) as f32;
    let (fx, fz) = front_axis_dir(front_axis);
    let (rx, rz) = (-fz, fx);

    let half_front = if fx.abs() > 0.5 {
        span_x * 0.5
    } else {
        span_z * 0.5
    };
    let half_side = if fx.abs() > 0.5 {
        span_z * 0.5
    } else {
        span_x * 0.5
    };

    // Representative mid-bay elevation height (focusing on ground-to-eave architectural band)
    let bay_h = span_h.clamp(5.0, 14.0);
    let mid_y = y0 as f32 + bay_h * 0.48;
    let bay_dist = (bay_h * 1.15).clamp(6.5, 16.0);

    // Panel 1: Straight-on Single Bay Elevation (front facade center)
    let bay_target = [
        cx + fx * (half_front * 0.85),
        mid_y,
        cz + fz * (half_front * 0.85),
    ];
    let pref_bay = [
        bay_target[0] + fx * bay_dist,
        mid_y + 0.5,
        bay_target[2] + fz * bay_dist,
    ];
    let cam_bay = resolve_clear_eye_cam(world, pref_bay, bay_target, y0);

    // Panel 2: Tight 45-degree Exterior Corner Sample (front-right corner quoining + eave miter)
    let corner_target = [
        cx + fx * (half_front * 0.88) + rx * (half_side * 0.88),
        mid_y + 0.6,
        cz + fz * (half_front * 0.88) + rz * (half_side * 0.88),
    ];
    let corner_dist = (bay_h * 1.22).clamp(7.0, 17.0);
    let diag = std::f32::consts::FRAC_1_SQRT_2;
    let pref_corner = [
        corner_target[0] + (fx + rx) * diag * corner_dist,
        mid_y + bay_h * 0.16,
        corner_target[2] + (fz + rz) * diag * corner_dist,
    ];
    let cam_corner = resolve_clear_eye_cam(world, pref_corner, corner_target, y0);

    let max_d = (span_x.max(span_z).max(span_h) * 3.0 + 96.0).clamp(160.0, 8192.0);
    let p_bay = render_panel_with_quality(
        world,
        &CameraView::new(
            cam_bay,
            bay_target,
            44.0,
            [pw, ph],
            max_d,
            time_of_day,
            None,
        ),
        quality,
    );
    let p_corner = render_panel_with_quality(
        world,
        &CameraView::new(
            cam_corner,
            corner_target,
            46.0,
            [pw, ph],
            max_d,
            time_of_day,
            None,
        ),
        quality,
    );

    let full_w = pw * 2;
    let mut canvas: ImageBuffer<Rgba<u8>, Vec<u8>> = ImageBuffer::new(full_w, ph);
    let panels = [
        (&p_bay, 0u32, "1 SINGLE BAY SAMPLE (FRONT)"),
        (&p_corner, pw, "2 EXTERIOR CORNER SAMPLE (45 DEG)"),
    ];
    for (bytes, ox, tag) in panels {
        if let Ok(im) = crate::io_guard::decode_image_standard(bytes) {
            let mut rgba = im.to_rgba8();
            crate::vision::draw_text_badge(
                &mut rgba,
                [8, 8],
                tag,
                1,
                [186, 230, 253],
                [10, 16, 28],
                0.84,
            );
            for y in 0..ph.min(rgba.height()) {
                for x in 0..pw.min(rgba.width()) {
                    canvas.put_pixel(ox + x, y, *rgba.get_pixel(x, y));
                }
            }
        }
    }
    let border = Rgba([22u8, 30, 44, 255]);
    for y in 0..ph {
        canvas.put_pixel(pw.saturating_sub(1), y, border);
        canvas.put_pixel(pw.min(full_w - 1), y, border);
    }

    let png = encode_rgba_image_png(&canvas, "render_bay_corner_sample_png")?;
    let meta = json!({
        "preset": "bay_corner_sample",
        "bounds": [x0, y0, z0, x1, y1, z1],
        "front_axis": front_axis,
        "quality": quality,
        "resolution": [full_w, ph],
        "shots": [
            { "panel": 1, "role": "single_bay_front", "cam": cam_bay, "look_at": bay_target },
            { "panel": 2, "role": "exterior_corner_45deg", "cam": cam_corner, "look_at": corner_target }
        ]
    });
    Ok((png, meta))
}
