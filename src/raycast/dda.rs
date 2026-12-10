use super::*;

/// Pure CPU Rayon camera raycaster (used for `--no-gpu` fallback and dual-renderer pixel parity tests).
pub fn render_camera_rgba_cpu_only(
    world: &World,
    eff_view: &CameraView<'_>,
    settings: &crate::gpu::RenderSettings,
) -> Vec<u8> {
    let CameraView {
        cam,
        look_at,
        fov_deg,
        width: w,
        height: h,
        max_dist,
        time_of_day,
        clip_y,
    } = *eff_view;
    let time_mode: u8 = match time_of_day.to_lowercase().as_str() {
        "sunset" | "dusk" | "golden" | "golden_hour" => 1,
        "twilight" | "evening" => 2,
        "night" => 3,
        _ => 0,
    };
    let ambient_scale: f32 = match time_mode {
        1 => 0.88,
        2 => 0.62,
        3 => 0.42,
        _ => 1.00,
    };

    let fx = look_at[0] - cam[0];
    let fy = look_at[1] - cam[1];
    let fz = look_at[2] - cam[2];
    let fl = (fx * fx + fy * fy + fz * fz).sqrt().max(1e-5);
    let fwd = [fx / fl, fy / fl, fz / fl];

    let up_ref = if fwd[1].abs() > 0.98 {
        [0.0, 0.0, -1.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let rx = fwd[1] * up_ref[2] - fwd[2] * up_ref[1];
    let ry = fwd[2] * up_ref[0] - fwd[0] * up_ref[2];
    let rz = fwd[0] * up_ref[1] - fwd[1] * up_ref[0];
    let rl = (rx * rx + ry * ry + rz * rz).sqrt().max(1e-5);
    let right = [rx / rl, ry / rl, rz / rl];
    let up = [
        right[1] * fwd[2] - right[2] * fwd[1],
        right[2] * fwd[0] - right[0] * fwd[2],
        right[0] * fwd[1] - right[1] * fwd[0],
    ];

    let sun_raw = settings
        .sun_dir_override
        .unwrap_or_else(|| match time_mode {
            // Low raking golden-hour side-light that carves reliefs, eaves, and plinth contact shadows
            1 => [0.84f32, 0.24, 0.48],
            2 | 3 => [-0.45f32, 0.58, -0.68],
            _ => [0.64f32, 0.58, 0.50],
        });
    let sl = (sun_raw[0] * sun_raw[0] + sun_raw[1] * sun_raw[1] + sun_raw[2] * sun_raw[2])
        .sqrt()
        .max(1e-5);
    let sun = [sun_raw[0] / sl, sun_raw[1] / sl, sun_raw[2] / sl];

    let aspect = w as f32 / h as f32;
    let is_ortho = fov_deg < 0.0;
    let (half_h, half_w) = if is_ortho {
        let oh = (-fov_deg).clamp(0.5, 2000.0);
        (oh, oh * aspect)
    } else {
        let hh = (fov_deg.clamp(10.0, 130.0).to_radians() * 0.5).tan();
        (hh, hh * aspect)
    };
    let is_vanilla = settings.vanilla;
    let is_transparent_bg = settings.transparent_bg;
    let bounds = world.info().bounds;
    let fog_start = if !is_vanilla && settings.fog_density > 0.0 {
        max_dist * 0.58
    } else {
        max_dist * 0.72
    };
    let point_lights = collect_emissive_lights(world, look_at, clip_y, 64);

    let rows: Vec<Vec<[u8; 4]>> = (0..h)
        .into_par_iter()
        .map(|py| {
            let ndc_y = 1.0 - 2.0 * ((py as f32 + 0.5) / h as f32);
            let mut row = Vec::with_capacity(w as usize);
            for px in 0..w {
                let ndc_x = 2.0 * ((px as f32 + 0.5) / w as f32) - 1.0;
                let (ray_o, rd) = if is_ortho {
                    let ro = [
                        cam[0] + right[0] * (ndc_x * half_w) + up[0] * (ndc_y * half_h),
                        cam[1] + right[1] * (ndc_x * half_w) + up[1] * (ndc_y * half_h),
                        cam[2] + right[2] * (ndc_x * half_w) + up[2] * (ndc_y * half_h),
                    ];
                    (ro, fwd)
                } else {
                    let dx = fwd[0] + right[0] * (ndc_x * half_w) + up[0] * (ndc_y * half_h);
                    let dy = fwd[1] + right[1] * (ndc_x * half_w) + up[1] * (ndc_y * half_h);
                    let dz = fwd[2] + right[2] * (ndc_x * half_w) + up[2] * (ndc_y * half_h);
                    let dl = (dx * dx + dy * dy + dz * dz).sqrt().max(1e-6);
                    (cam, [dx / dl, dy / dl, dz / dl])
                };

                let sun_dot = rd[0] * sun[0] + rd[1] * sun[1] + rd[2] * sun[2];
                let bg_sky = sky_color(rd[1], sun_dot, time_mode);

                let mut t_enter = 0.0f32;
                let mut t_exit = max_dist;
                if let Some(ref b) = bounds {
                    let bmin = [b.min_x as f32 - 1.0, b.min_y as f32 - 1.0, b.min_z as f32 - 1.0];
                    let bmax_y = match clip_y {
                        Some(cy) => (b.max_y as f32 + 2.0).min((cy + 1) as f32 + 0.05),
                        None => b.max_y as f32 + 2.0,
                    };
                    let bmax = [b.max_x as f32 + 2.0, bmax_y, b.max_z as f32 + 2.0];
                    let mut hit_box = true;
                    for a in 0..3 {
                        if rd[a].abs() < 1e-7 {
                            if ray_o[a] < bmin[a] || ray_o[a] > bmax[a] {
                                hit_box = false;
                                break;
                            }
                        } else {
                            let inv = 1.0 / rd[a];
                            let mut t0 = (bmin[a] - ray_o[a]) * inv;
                            let mut t1 = (bmax[a] - ray_o[a]) * inv;
                            if t0 > t1 {
                                std::mem::swap(&mut t0, &mut t1);
                            }
                            t_enter = t_enter.max(t0);
                            t_exit = t_exit.min(t1);
                            if t_enter > t_exit {
                                hit_box = false;
                                break;
                            }
                        }
                    }
                    if !hit_box {
                        if is_transparent_bg {
                            row.push([0, 0, 0, 0]);
                        } else {
                            row.push([(bg_sky[0] * 255.0) as u8, (bg_sky[1] * 255.0) as u8, (bg_sky[2] * 255.0) as u8, 255]);
                        }
                        continue;
                    }
                } else {
                    if is_transparent_bg {
                        row.push([0, 0, 0, 0]);
                    } else {
                        row.push([(bg_sky[0] * 255.0) as u8, (bg_sky[1] * 255.0) as u8, (bg_sky[2] * 255.0) as u8, 255]);
                    }
                    continue;
                }

                let start_t = (t_enter - 0.02).max(0.0);
                let ox = ray_o[0] + rd[0] * start_t;
                let oy = ray_o[1] + rd[1] * start_t;
                let oz = ray_o[2] + rd[2] * start_t;

                let step_x = if rd[0] >= 0.0 { 1 } else { -1 };
                let step_y = if rd[1] >= 0.0 { 1 } else { -1 };
                let step_z = if rd[2] >= 0.0 { 1 } else { -1 };
                let tdx = if rd[0].abs() > 1e-7 { (1.0 / rd[0]).abs() } else { 1e9 };
                let tdy = if rd[1].abs() > 1e-7 { (1.0 / rd[1]).abs() } else { 1e9 };
                let tdz = if rd[2].abs() > 1e-7 { (1.0 / rd[2]).abs() } else { 1e9 };

                let mut ix = ox.floor() as i32;
                let mut iy = oy.floor() as i32;
                let mut iz = oz.floor() as i32;
                let mut tmx = if rd[0] > 0.0 { ((ix + 1) as f32 - ox) * tdx } else { (ox - ix as f32) * tdx };
                let mut tmy = if rd[1] > 0.0 { ((iy + 1) as f32 - oy) * tdy } else { (oy - iy as f32) * tdy };
                let mut tmz = if rd[2] > 0.0 { ((iz + 1) as f32 - oz) * tdz } else { (oz - iz as f32) * tdz };

                let mut acc_rgb = [0.0f32; 3];
                let mut acc_alpha = 0.0f32;
                let mut last_axis = 1u8;
                let mut cur_t = 0.0f32;
                let limit_t = t_exit - start_t;
                let mut prev_id = 0u16;

                let mut cached_ck = (i32::MIN, i32::MIN);
                let mut cached_col: Option<&crate::world::ChunkCol> = None;

                // Empty-Chunk & Empty-Section Skipping DDA Loop!
                for _ in 0..16384 {
                    if cur_t > limit_t || acc_alpha >= 0.97 {
                        break;
                    }
                    let cx = ix.div_euclid(16);
                    let cz = iz.div_euclid(16);
                    if (cx, cz) != cached_ck {
                        cached_ck = (cx, cz);
                        cached_col = world.chunks.get(&(cx, cz));
                    }

                    // FAST SKIP #1: Entire 16x16 chunk column is empty -> jump straight across it!
                    let col = match cached_col {
                        Some(c) if c.non_air > 0 => c,
                        _ => {
                            let tx16 = next_cell16_t(ox, rd[0], cx);
                            let tz16 = next_cell16_t(oz, rd[2], cz);
                            let jump_t = tx16.min(tz16);
                            if jump_t <= cur_t + 1e-4 {
                                cur_t += 0.01;
                            } else {
                                last_axis = if tx16 < tz16 { 0 } else { 2 };
                                cur_t = jump_t + 1e-4;
                            }
                            let nx = ox + rd[0] * cur_t;
                            let ny = oy + rd[1] * cur_t;
                            let nz = oz + rd[2] * cur_t;
                            ix = nx.floor() as i32;
                            iy = ny.floor() as i32;
                            iz = nz.floor() as i32;
                            tmx = if rd[0] > 0.0 { ((ix + 1) as f32 - ox) * tdx } else { (ox - ix as f32) * tdx };
                            tmy = if rd[1] > 0.0 { ((iy + 1) as f32 - oy) * tdy } else { (oy - iy as f32) * tdy };
                            tmz = if rd[2] > 0.0 { ((iz + 1) as f32 - oz) * tdz } else { (oz - iz as f32) * tdz };
                            prev_id = 0;
                            continue;
                        }
                    };

                    // FAST SKIP #2: Entire 16x16x16 vertical section is air -> jump straight to next 16^3 cell!
                    let sy = iy.div_euclid(16);
                    let sec = match col.sections.get(&sy) {
                        Some(s) if s.non_air > 0 => s,
                        _ => {
                            let tx16 = next_cell16_t(ox, rd[0], cx);
                            let ty16 = next_cell16_t(oy, rd[1], sy);
                            let tz16 = next_cell16_t(oz, rd[2], cz);
                            let jump_t = tx16.min(ty16).min(tz16);
                            if jump_t <= cur_t + 1e-4 {
                                cur_t += 0.01;
                            } else {
                                last_axis = if tx16 <= ty16 && tx16 <= tz16 {
                                    0
                                } else if ty16 <= tz16 {
                                    1
                                } else {
                                    2
                                };
                                cur_t = jump_t + 1e-4;
                            }
                            let nx = ox + rd[0] * cur_t;
                            let ny = oy + rd[1] * cur_t;
                            let nz = oz + rd[2] * cur_t;
                            ix = nx.floor() as i32;
                            iy = ny.floor() as i32;
                            iz = nz.floor() as i32;
                            tmx = if rd[0] > 0.0 { ((ix + 1) as f32 - ox) * tdx } else { (ox - ix as f32) * tdx };
                            tmy = if rd[1] > 0.0 { ((iy + 1) as f32 - oy) * tdy } else { (oy - iy as f32) * tdy };
                            tmz = if rd[2] > 0.0 { ((iz + 1) as f32 - oz) * tdz } else { (oz - iz as f32) * tdz };
                            prev_id = 0;
                            continue;
                        }
                    };

                    let next_t = tmx.min(tmy).min(tmz);
                    let id = if clip_y.is_some_and(|cy| iy > cy) {
                        0
                    } else {
                        sec.get(ix.rem_euclid(16) as usize, iy.rem_euclid(16) as usize, iz.rem_euclid(16) as usize)
                    };
                    if id != 0 && !(id == prev_id && world.palette.vis(id).transparent) {
                        let vis = world.palette.vis(id);

                        type ResolvedRayHit = (f32, u8, i8, [u8; 4], f32, [f32; 3], bool);
                        let live_baked_holder = if let Some(cc) = world
                            .block_entities
                            .get(&(ix, iy, iz))
                            .and_then(|be| be.copycat.as_ref())
                        {
                            world.palette.bake_copycat_model(id, cc)
                        } else if let Some(kind) = vis.live_mod_conn {
                            let nb = [
                                world.get_id(ix, iy + 1, iz),
                                world.get_id(ix, iy - 1, iz),
                                world.get_id(ix + 1, iy, iz),
                                world.get_id(ix - 1, iy, iz),
                                world.get_id(ix, iy, iz + 1),
                                world.get_id(ix, iy, iz - 1),
                            ];
                            let mask = world.palette.live_mod_conn_mask(id, kind, nb);
                            world.palette.bake_live_mod_conn(id, kind, mask)
                        } else {
                            None
                        };
                        let active_baked = live_baked_holder.as_ref().or(vis.baked_model.as_ref());
                        let resolved_hit: Option<ResolvedRayHit> = if let Some(baked) = active_baked {
                            let local_o = [ox - ix as f32, oy - iy as f32, oz - iz as f32];
                            intersect_custom_model_cpu(world, baked, local_o, rd, cur_t.max(0.0), next_t + 1e-4).map(|ch| {
                                (ch.t, ch.axis, ch.sgn, ch.tex, shade_from_normal_cpu(ch.nrm), ch.nrm, ch.tint)
                            })
                        } else if let BlockShape::Fluid { is_lava, .. } = vis.shape {
                            let sample_nb = |dx: i32, dy: i32, dz: i32| -> (bool, bool, u8) {
                                let ny = iy + dy;
                                if clip_y.is_some_and(|cy| ny > cy) {
                                    return (false, false, 0);
                                }
                                let nid = world.get_id(ix + dx, ny, iz + dz);
                                if nid == 0 {
                                    return (false, false, 0);
                                }
                                let nv = world.palette.vis(nid);
                                match nv.shape {
                                    BlockShape::Fluid { level: nl, is_lava: nlava } if nlava == is_lava => (true, false, nl),
                                    _ if !is_lava && nv.is_waterlogged => (true, false, 0),
                                    _ => (false, nv.is_full_cube, 0),
                                }
                            };
                            let corners = fluid_corner_heights(sample_nb);
                            let entry_sgn = match last_axis {
                                0 => -step_x as i8,
                                1 => -step_y as i8,
                                _ => -step_z as i8,
                            };
                            let prev_same_fluid = prev_id != 0 && {
                                let pv = world.palette.vis(prev_id);
                                matches!(pv.shape, BlockShape::Fluid { is_lava: pl, .. } if pl == is_lava)
                                    || (!is_lava && pv.is_waterlogged)
                            };
                            let local_o = [ox - ix as f32, oy - iy as f32, oz - iz as f32];
                            intersect_fluid_sloped_cpu(
                                local_o,
                                rd,
                                (cur_t.max(0.0), next_t),
                                (last_axis, entry_sgn, prev_same_fluid),
                                corners,
                            )
                            .map(|(hit_t, hit_axis, hit_sign, nrm)| {
                                let hx = ox + rd[0] * hit_t;
                                let hy = oy + rd[1] * hit_t;
                                let hz = oz + rd[2] * hit_t;
                                let fx_u = (hx - ix as f32).clamp(0.0, 0.9999);
                                let fy_u = (hy - iy as f32).clamp(0.0, 0.9999);
                                let fz_u = (hz - iz as f32).clamp(0.0, 0.9999);
                                let is_sloped = (corners[0] - corners[1]).abs() > 0.01
                                    || (corners[1] - corners[2]).abs() > 0.01
                                    || (corners[2] - corners[3]).abs() > 0.01;
                                let (tile, u, v, face_shade) = match hit_axis {
                                    1 => {
                                        if hit_sign < 0 {
                                            (vis.bottom_tile, fx_u, fz_u, 0.58)
                                        } else {
                                            (if is_sloped { vis.side_tile } else { vis.top_tile }, fx_u, fz_u, shade_from_normal_cpu(nrm))
                                        }
                                    }
                                    0 => (vis.side_tile, fz_u, 1.0 - fy_u, if hit_sign < 0 { 0.78 } else { 0.86 }),
                                    _ => (vis.side_tile, fx_u, 1.0 - fy_u, if hit_sign < 0 { 0.72 } else { 0.90 }),
                                };
                                let tex = world.palette.sample_tile(tile, u, v);
                                (hit_t, hit_axis, hit_sign, tex, face_shade, nrm, false)
                            })
                        } else {
                            let hit_info: Option<(f32, u8, i8)> = if vis.shape == BlockShape::FullCube {
                                let sgn = match last_axis {
                                    0 => -step_x as i8,
                                    1 => -step_y as i8,
                                    _ => -step_z as i8,
                                };
                                Some((cur_t, last_axis, sgn))
                            } else {
                                let (cxn, cxp, czn, czp) = match vis.shape {
                                    BlockShape::WallPost | BlockShape::FencePost | BlockShape::PaneThin => (
                                        shape_connects(vis.shape, world.palette.vis(world.get_id(ix - 1, iy, iz))),
                                        shape_connects(vis.shape, world.palette.vis(world.get_id(ix + 1, iy, iz))),
                                        shape_connects(vis.shape, world.palette.vis(world.get_id(ix, iy, iz - 1))),
                                        shape_connects(vis.shape, world.palette.vis(world.get_id(ix, iy, iz + 1))),
                                    ),
                                    _ => (false, false, false, false),
                                };
                                let wall_tall = matches!(vis.shape, BlockShape::WallPost) && {
                                    let av = world.palette.vis(world.get_id(ix, iy + 1, iz));
                                    av.is_full_cube || matches!(av.shape, BlockShape::WallPost)
                                };
                                let (boxes, n_boxes) = crate::palette::build_sub_boxes_ex(vis.shape, cxn, cxp, czn, czp, wall_tall);
                                let local_o = [ox - ix as f32, oy - iy as f32, oz - iz as f32];
                                let mut best: Option<(f32, u8, i8)> = None;
                                for b in &boxes[..n_boxes] {
                                    if let Some((th, ax, sg)) = intersect_sub_box(local_o, rd, *b, cur_t.max(0.0), next_t + 1e-4)
                                        && best.is_none_or(|(bt, _, _)| th < bt) {
                                            best = Some((th, ax, sg));
                                        }
                                }
                                best
                            };
                            hit_info.map(|(hit_t, hit_axis, hit_sign)| {
                                let hx = ox + rd[0] * hit_t;
                                let hy = oy + rd[1] * hit_t;
                                let hz = oz + rd[2] * hit_t;
                                let fx_u = (hx - ix as f32).clamp(0.0, 0.9999);
                                let fy_u = (hy - iy as f32).clamp(0.0, 0.9999);
                                let fz_u = (hz - iz as f32).clamp(0.0, 0.9999);
                                let (tile, u, v, face_shade, nrm) = match hit_axis {
                                    1 => {
                                        if hit_sign < 0 {
                                            (vis.bottom_tile, fx_u, fz_u, 0.58, [0.0, -1.0, 0.0])
                                        } else {
                                            (vis.top_tile, fx_u, fz_u, 1.00, [0.0, 1.0, 0.0])
                                        }
                                    }
                                    0 => (
                                        vis.side_tile,
                                        fz_u,
                                        1.0 - fy_u,
                                        if hit_sign < 0 { 0.78 } else { 0.86 },
                                        [hit_sign as f32, 0.0, 0.0],
                                    ),
                                    _ => (
                                        vis.side_tile,
                                        fx_u,
                                        1.0 - fy_u,
                                        if hit_sign < 0 { 0.72 } else { 0.90 },
                                        [0.0, 0.0, hit_sign as f32],
                                    ),
                                };
                                let tex = world.palette.sample_tile(tile, u, v);
                                (hit_t, hit_axis, hit_sign, tex, face_shade, nrm, false)
                            })
                        };

                        // Pillar 2: translucent static water volume inside `waterlogged=true` blocks (CPU fallback 1:1 with GPU)!
                        if vis.is_waterlogged {
                            let above_is_w = if clip_y.is_some_and(|cy| iy + 1 > cy) {
                                false
                            } else {
                                let aid = world.get_id(ix, iy + 1, iz);
                                aid != 0 && {
                                    let av = world.palette.vis(aid);
                                    av.is_water || av.is_waterlogged
                                }
                            };
                            let prev_is_w = prev_id != 0 && {
                                let pv = world.palette.vis(prev_id);
                                pv.is_water || pv.is_waterlogged
                            };
                            let wh: f32 = if above_is_w { 1.0 } else { 8.0 / 9.0 };
                            let local_o = [ox - ix as f32, oy - iy as f32, oz - iz as f32];
                            let entry_y = local_o[1] + rd[1] * cur_t.max(0.0);
                            if (!prev_is_w || entry_y > wh + 1e-4)
                                && let Some((wt, wax, wsgn)) = intersect_sub_box(
                                    local_o,
                                    rd,
                                    [0.0, 0.0, 0.0, 1.0, wh, 1.0],
                                    cur_t.max(0.0),
                                    next_t + 1e-4,
                                )
                            {
                                    let solid_ahead = resolved_hit.is_some_and(|(st, _, _, stex, _, _, _)| {
                                        let s_empty = !vis.transparent && (stex[3] as f32 / 255.0) < 0.08;
                                        !s_empty && st <= wt + 1e-4
                                    });
                                    if !solid_ahead {
                                        let hx_w = ox + rd[0] * wt;
                                        let hy_w = oy + rd[1] * wt;
                                        let hz_w = oz + rd[2] * wt;
                                        let fx_w = (hx_w - ix as f32).clamp(0.0, 0.9999);
                                        let fy_w = (hy_w - iy as f32).clamp(0.0, 0.9999);
                                        let fz_w = (hz_w - iz as f32).clamp(0.0, 0.9999);
                                        let (wu, wv, wfsh, wnrm) = match wax {
                                            1 => (
                                                fx_w,
                                                fz_w,
                                                if wsgn < 0 { 0.58 } else { 1.00 },
                                                [0.0, wsgn as f32, 0.0],
                                            ),
                                            0 => (
                                                fz_w,
                                                1.0 - fy_w,
                                                if wsgn < 0 { 0.78 } else { 0.86 },
                                                [wsgn as f32, 0.0, 0.0],
                                            ),
                                            _ => (
                                                fx_w,
                                                1.0 - fy_w,
                                                if wsgn < 0 { 0.72 } else { 0.90 },
                                                [0.0, 0.0, wsgn as f32],
                                            ),
                                        };
                                        let wtex = world.palette.sample_tile(world.palette.water_tile(), wu, wv);
                                        let wbase = [
                                            wtex[0] as f32 / 255.0,
                                            wtex[1] as f32 / 255.0,
                                            wtex[2] as f32 / 255.0,
                                        ];
                                        let mut wcol = if is_vanilla {
                                            let vf = match wax {
                                                1 => if wsgn < 0 { 0.50 } else { 1.00 },
                                                0 => 0.60,
                                                _ => 0.80,
                                            };
                                            [wbase[0] * vf, wbase[1] * vf, wbase[2] * vf]
                                        } else {
                                            let sun_v = if wnrm[0] * sun[0] + wnrm[1] * sun[1] + wnrm[2] * sun[2] > 0.05 {
                                                trace_shadow(
                                                    world,
                                                    hx_w + wnrm[0] * 0.06,
                                                    hy_w + wnrm[1] * 0.06,
                                                    hz_w + wnrm[2] * 0.06,
                                                    sun,
                                                    110.0,
                                                    clip_y,
                                                )
                                            } else {
                                                0.55
                                            };
                                            let sh = wfsh * (0.36 + 0.64 * sun_v) * ambient_scale;
                                            [wbase[0] * sh, wbase[1] * sh, wbase[2] * sh]
                                        };
                                        let total_dw = start_t + wt;
                                        if !is_transparent_bg && total_dw > fog_start {
                                            let ft = ((total_dw - fog_start) / (max_dist - fog_start).max(1.0)).clamp(0.0, 0.88);
                                            wcol = lerp3(wcol, bg_sky, ft * ft);
                                        }
                                        let walpha = 0.58;
                                        let rem_w = 1.0 - acc_alpha;
                                        acc_rgb[0] += wcol[0] * walpha * rem_w;
                                        acc_rgb[1] += wcol[1] * walpha * rem_w;
                                        acc_rgb[2] += wcol[2] * walpha * rem_w;
                                        acc_alpha += walpha * rem_w;
                                    }
                            }
                        }

                        if let Some((hit_t, hit_axis, hit_sign, tex, face_shade, nrm, custom_tint)) = resolved_hit {
                            let hx = ox + rd[0] * hit_t;
                            let hy = oy + rd[1] * hit_t;
                            let hz = oz + rd[2] * hit_t;
                            let fx_u = (hx - ix as f32).clamp(0.0, 0.9999);
                            let fy_u = (hy - iy as f32).clamp(0.0, 0.9999);
                            let fz_u = (hz - iz as f32).clamp(0.0, 0.9999);

                            let mut alpha = (tex[3] as f32) / 255.0;
                            if !vis.transparent {
                                alpha = if alpha < 0.08 { 0.0 } else { 1.0 };
                            } else if vis.is_water {
                                alpha = 0.58;
                            } else if alpha < 0.08 {
                                alpha = 0.0;
                            }

                            if alpha > 0.01 {
                                let tint_c = if custom_tint { 2 } else { camera_tint_code(&vis.base_name) };
                                let base_rgb = apply_camera_tint_cpu(
                                    [tex[0] as f32 / 255.0, tex[1] as f32 / 255.0, tex[2] as f32 / 255.0],
                                    tint_c,
                                    hit_axis,
                                    hit_sign,
                                );
                                let mut col_rgb = if vis.emissive {
                                    let em = if is_vanilla { 1.04 } else { 1.22 };
                                    [base_rgb[0] * em, base_rgb[1] * em, base_rgb[2] * em]
                                } else {
                                    let ao = compute_voxel_ao_cpu(
                                        world,
                                        [ix, iy, iz],
                                        hit_axis,
                                        hit_sign,
                                        [fx_u, fy_u, fz_u],
                                        clip_y,
                                    );
                                    if is_vanilla {
                                        let v_face = match hit_axis {
                                            1 => if hit_sign < 0 { 0.50 } else { 1.00 },
                                            0 => 0.60,
                                            _ => 0.80,
                                        };
                                        let v_ao = 0.56 + 0.44 * ao;
                                        let sky_tint: [f32; 3] = match time_mode {
                                            1 => [0.96, 0.82, 0.72],
                                            2 => [0.58, 0.62, 0.76],
                                            3 => [0.34, 0.39, 0.54],
                                            _ => [1.00, 1.00, 1.00],
                                        };
                                        let pt = gather_point_lights_cpu(
                                            world,
                                            &point_lights,
                                            [hx, hy, hz],
                                            nrm,
                                            time_mode,
                                            clip_y,
                                        );
                                        let l0 = sky_tint[0].max(pt[0] * 0.935);
                                        let l1 = sky_tint[1].max(pt[1] * 0.816);
                                        let l2 = sky_tint[2].max(pt[2] * 0.663);
                                        [
                                            base_rgb[0] * l0 * v_face * v_ao,
                                            base_rgb[1] * l1 * v_face * v_ao,
                                            base_rgb[2] * l2 * v_face * v_ao,
                                        ]
                                    } else {
                                        let ndotl = (nrm[0] * sun[0] + nrm[1] * sun[1] + nrm[2] * sun[2])
                                            .max(0.0);
                                        let sun_vis = if ndotl > 0.05 {
                                            trace_shadow(
                                                world,
                                                hx + nrm[0] * 0.06,
                                                hy + nrm[1] * 0.06,
                                                hz + nrm[2] * 0.06,
                                                sun,
                                                110.0,
                                                clip_y,
                                            )
                                        } else if settings.cinematic || time_mode == 1 {
                                            0.0
                                        } else {
                                            0.55
                                        };
                                        let pt = gather_point_lights_cpu(
                                            world,
                                            &point_lights,
                                            [hx, hy, hz],
                                            nrm,
                                            time_mode,
                                            clip_y,
                                        );
                                        if settings.cinematic || time_mode == 1 {
                                            // Warm directional key sun + cool sky-dome shadow fill + deepened contact AO
                                            let contact_ao = ao.powf(1.22);
                                            let (key_rgb, fill_rgb): ([f32; 3], [f32; 3]) = match time_mode {
                                                1 => ([1.18, 0.94, 0.72], [0.46, 0.54, 0.74]), // golden-hour warm/cool split
                                                2 => ([0.62, 0.66, 0.88], [0.34, 0.40, 0.58]),
                                                3 => ([0.36, 0.44, 0.66], [0.22, 0.27, 0.42]),
                                                _ => ([1.06, 1.02, 0.94], [0.64, 0.72, 0.86]), // crisp cinematic daylight
                                            };
                                            let key_w = (0.28 + 0.72 * ndotl) * sun_vis * face_shade * ambient_scale;
                                            let fill_w = (0.34 + 0.14 * nrm[1].max(0.0)) * face_shade * ambient_scale * contact_ao;
                                            [
                                                base_rgb[0] * (fill_rgb[0] * fill_w + key_rgb[0] * key_w * (0.45 + 0.55 * contact_ao) + pt[0]),
                                                base_rgb[1] * (fill_rgb[1] * fill_w + key_rgb[1] * key_w * (0.45 + 0.55 * contact_ao) + pt[1]),
                                                base_rgb[2] * (fill_rgb[2] * fill_w + key_rgb[2] * key_w * (0.45 + 0.55 * contact_ao) + pt[2]),
                                            ]
                                        } else {
                                            let sh = face_shade * (0.36 + 0.64 * sun_vis) * ambient_scale * ao;
                                            [
                                                base_rgb[0] * (sh + pt[0]),
                                                base_rgb[1] * (sh + pt[1]),
                                                base_rgb[2] * (sh + pt[2]),
                                            ]
                                        }
                                    }
                                };
                                let total_d = start_t + hit_t;
                                if !is_transparent_bg && total_d > fog_start {
                                    let ft = ((total_d - fog_start) / (max_dist - fog_start).max(1.0)).clamp(0.0, 0.88);
                                    col_rgb = lerp3(col_rgb, bg_sky, ft * ft);
                                }
                                let rem = 1.0 - acc_alpha;
                                acc_rgb[0] += col_rgb[0] * alpha * rem;
                                acc_rgb[1] += col_rgb[1] * alpha * rem;
                                acc_rgb[2] += col_rgb[2] * alpha * rem;
                                acc_alpha += alpha * rem;
                            }
                        }
                    }
                    prev_id = id;

                    if tmx < tmy && tmx < tmz {
                        cur_t = tmx;
                        ix += step_x;
                        tmx += tdx;
                        last_axis = 0;
                    } else if tmy < tmz {
                        cur_t = tmy;
                        iy += step_y;
                        tmy += tdy;
                        last_axis = 1;
                    } else {
                        cur_t = tmz;
                        iz += step_z;
                        tmz += tdz;
                        last_axis = 2;
                    }
                }

                if is_transparent_bg {
                    if acc_alpha <= 0.0005 {
                        row.push([0, 0, 0, 0]);
                    } else {
                        let inv_a = 1.0 / acc_alpha.clamp(0.0005, 1.0);
                        row.push([
                            ((acc_rgb[0] * inv_a).clamp(0.0, 1.0) * 255.0) as u8,
                            ((acc_rgb[1] * inv_a).clamp(0.0, 1.0) * 255.0) as u8,
                            ((acc_rgb[2] * inv_a).clamp(0.0, 1.0) * 255.0) as u8,
                            (acc_alpha.clamp(0.0, 1.0) * 255.0) as u8,
                        ]);
                    }
                } else {
                    let rem = (1.0 - acc_alpha).max(0.0);
                    let final_c = [
                        (acc_rgb[0] + bg_sky[0] * rem).clamp(0.0, 1.0),
                        (acc_rgb[1] + bg_sky[1] * rem).clamp(0.0, 1.0),
                        (acc_rgb[2] + bg_sky[2] * rem).clamp(0.0, 1.0),
                    ];
                    row.push([
                        (final_c[0] * 255.0) as u8,
                        (final_c[1] * 255.0) as u8,
                        (final_c[2] * 255.0) as u8,
                        255,
                    ]);
                }
            }
            row
        })
        .collect();

    let mut rgba_out = Vec::with_capacity((w as usize) * (h as usize) * 4);
    for row in rows {
        for px in row {
            rgba_out.extend_from_slice(&px);
        }
    }
    rgba_out
}
