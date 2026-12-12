use super::*;

// ============================================================================
// PRO v1.0.2: BLOCK STATE VISUAL PREVIEW (`render_block_states`) & CONTACT SHEET
// ============================================================================

#[derive(Debug, Clone)]
pub struct BlockStatePreviewItem {
    pub index: usize,
    pub input_label: String,
    pub canonical_spec: String,
    pub base_name: String,
    pub is_air: bool,
    pub is_modded: bool,
    pub is_known: bool,
    pub has_custom_model: bool,
    pub box_count: usize,
    pub shape_name: String,
    pub rgb: [u8; 3],
    pub transparent: bool,
    pub emissive: bool,
    pub properties: Option<std::collections::BTreeMap<String, Vec<String>>>,
    pub tile_size: u32,
    pub rgba: Vec<u8>,
    pub png: Vec<u8>,
}

pub(super) fn block_shape_label(shape: BlockShape) -> &'static str {
    match shape {
        BlockShape::FullCube => "full_cube",
        BlockShape::SlabBottom => "slab_bottom",
        BlockShape::SlabTop => "slab_top",
        BlockShape::Stair { .. } => "stairs",
        BlockShape::WallPost => "wall",
        BlockShape::FencePost => "fence",
        BlockShape::FenceGate { .. } => "fence_gate",
        BlockShape::PaneThin => "pane",
        BlockShape::Door { .. } => "door",
        BlockShape::Trapdoor { .. } => "trapdoor",
        BlockShape::Lantern { .. } => "lantern",
        BlockShape::ChainRod { .. } => "chain",
        BlockShape::EndRod { .. } => "end_rod",
        BlockShape::Torch => "torch",
        BlockShape::WallTorch { .. } => "wall_torch",
        BlockShape::CrossPlant => "cross_plant",
        BlockShape::Carpet => "carpet",
        BlockShape::Sign { .. } => "sign",
        BlockShape::Bed => "bed",
        BlockShape::WallFlat { .. } => "wall_flat",
        BlockShape::PressurePlate => "pressure_plate",
        BlockShape::Button { .. } => "button",
        BlockShape::Banner { .. } => "banner",
        BlockShape::Campfire => "campfire",
        BlockShape::FlowerPot { .. } => "flower_pot",
        BlockShape::Anvil { .. } => "anvil",
        BlockShape::Grindstone { .. } => "grindstone",
        BlockShape::Hopper => "hopper",
        BlockShape::ChestLike => "chest",
        BlockShape::Lectern { .. } => "lectern",
        BlockShape::Cauldron => "cauldron",
        BlockShape::Bell => "bell",
        BlockShape::HangingSign { .. } => "hanging_sign",
        BlockShape::Fluid { is_lava, .. } => {
            if is_lava {
                "lava_fluid"
            } else {
                "water_fluid"
            }
        }
    }
}

#[inline]
pub(super) fn preview_face_shade(n: [f32; 3], emissive: bool) -> f32 {
    if emissive {
        return 1.04;
    }
    // Crisp Minecraft-authentic directional shading: +Y=1.00, ±Z=0.80, ±X=0.64, -Y=0.50
    let w2 = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).max(1e-5);
    let sy = if n[1] >= 0.0 { 1.00 } else { 0.50 };
    let sz = if n[2] >= 0.0 { 0.82 } else { 0.76 };
    let sx = if n[0] >= 0.0 { 0.66 } else { 0.60 };
    ((sx * n[0] * n[0] + sy * n[1] * n[1] + sz * n[2] * n[2]) / w2).clamp(0.46, 1.0)
}

#[inline]
pub(super) fn intersect_aabb_both(
    ro: [f32; 3],
    rd: [f32; 3],
    bmin: [f32; 3],
    bmax: [f32; 3],
) -> Option<(f32, u8, i8, f32, u8, i8)> {
    let mut t_en = -1e30f32;
    let mut t_ex = 1e30f32;
    let mut en_ax = 1u8;
    let mut en_sg = 1i8;
    let mut ex_ax = 1u8;
    let mut ex_sg = -1i8;
    for a in 0..3 {
        let mut mn = bmin[a].min(bmax[a]);
        let mut mx = bmin[a].max(bmax[a]);
        if mx - mn < 0.004 {
            mn -= 0.002;
            mx += 0.002;
        }
        if rd[a].abs() < 1e-7 {
            if ro[a] < mn || ro[a] > mx {
                return None;
            }
        } else {
            let inv = 1.0 / rd[a];
            let mut t0 = (mn - ro[a]) * inv;
            let mut t1 = (mx - ro[a]) * inv;
            let mut sg0 = -1i8;
            let mut sg1 = 1i8;
            if t0 > t1 {
                std::mem::swap(&mut t0, &mut t1);
                std::mem::swap(&mut sg0, &mut sg1);
            }
            if t0 > t_en {
                t_en = t0;
                en_ax = a as u8;
                en_sg = sg0;
            }
            if t1 < t_ex {
                t_ex = t1;
                ex_ax = a as u8;
                ex_sg = sg1;
            }
            if t_en > t_ex {
                return None;
            }
        }
    }
    if t_ex < 0.0 {
        return None;
    }
    Some((t_en, en_ax, en_sg, t_ex, ex_ax, ex_sg))
}

pub(super) fn compute_preview_framing_aabb(
    vis: &crate::palette::BlockVisual,
) -> ([f32; 3], [f32; 3]) {
    // Keep canonical [0,1]^3 reference cube so top/bottom slabs, hanging/floor lanterns, and thin plates
    // remain visually distinguishable by height; expand seamlessly when overhanging mod models exceed [0,1]^3!
    let mut mn = [0.0f32; 3];
    let mut mx = [1.0f32; 3];
    if let Some(ref baked) = vis.baked_model {
        for b in &baked.boxes {
            for ix in 0..2 {
                for iy in 0..2 {
                    for iz in 0..2 {
                        let p = [
                            if ix == 0 { b.bmin[0] } else { b.bmax[0] },
                            if iy == 0 { b.bmin[1] } else { b.bmax[1] },
                            if iz == 0 { b.bmin[2] } else { b.bmax[2] },
                        ];
                        let w = if b.has_rot {
                            let r = crate::mod_models::mat3_vec(b.rot, p);
                            [r[0] + b.trans[0], r[1] + b.trans[1], r[2] + b.trans[2]]
                        } else {
                            p
                        };
                        for a in 0..3 {
                            mn[a] = mn[a].min(w[a].clamp(-1.5, 2.5));
                            mx[a] = mx[a].max(w[a].clamp(-1.5, 2.5));
                        }
                    }
                }
            }
        }
    }
    (mn, mx)
}

pub(super) fn eval_single_block_ray(
    palette: &crate::palette::Palette,
    vis_opt: Option<&crate::palette::BlockVisual>,
    is_air: bool,
    is_missing: bool,
    ro: [f32; 3],
    rd: [f32; 3],
) -> [f32; 4] {
    if is_air {
        return [0.0, 0.0, 0.0, 0.0];
    }
    if is_missing || vis_opt.is_none() {
        // Classic unmistakable purple-black 4x4 missing-texture checkerboard cube
        if let Some((t_en, ax, sg, _, _, _)) =
            intersect_aabb_both(ro, rd, [0.0, 0.0, 0.0], [1.0, 1.0, 1.0])
            && t_en >= 0.0
        {
            let hp = [
                ro[0] + rd[0] * t_en,
                ro[1] + rd[1] * t_en,
                ro[2] + rd[2] * t_en,
            ];
            let (u, v) = match ax {
                1 => (hp[0], hp[2]),
                0 => (hp[2], 1.0 - hp[1]),
                _ => (hp[0], 1.0 - hp[1]),
            };
            let cx = (u.clamp(0.0, 0.9999) * 4.0).floor() as i32;
            let cy = (v.clamp(0.0, 0.9999) * 4.0).floor() as i32;
            let base = if ((cx + cy) & 1) == 0 {
                [0.97f32, 0.04, 0.95]
            } else {
                [0.09f32, 0.09, 0.11]
            };
            let n = match ax {
                0 => [sg as f32, 0.0, 0.0],
                1 => [0.0, sg as f32, 0.0],
                _ => [0.0, 0.0, sg as f32],
            };
            let sh = preview_face_shade(n, false);
            return [base[0] * sh, base[1] * sh, base[2] * sh, 1.0];
        }
        return [0.0, 0.0, 0.0, 0.0];
    }

    let Some(vis) = vis_opt else {
        return [0.0, 0.0, 0.0, 0.0];
    };
    let mut hits: Vec<(f32, [f32; 3], f32)> = Vec::with_capacity(8);

    if let Some(ref baked) = vis.baked_model {
        for b in &baked.boxes {
            let (ro_l, rd_l) = if b.has_rot {
                let dl = [ro[0] - b.trans[0], ro[1] - b.trans[1], ro[2] - b.trans[2]];
                (
                    crate::mod_models::mat3_transpose_vec(b.rot, dl),
                    crate::mod_models::mat3_transpose_vec(b.rot, rd),
                )
            } else {
                (ro, rd)
            };
            let Some((t_en, en_ax, en_sg, t_ex, ex_ax, ex_sg)) =
                intersect_aabb_both(ro_l, rd_l, b.bmin, b.bmax)
            else {
                continue;
            };
            let axis_flip = [
                if b.bmin[0] > b.bmax[0] { -1i8 } else { 1i8 },
                if b.bmin[1] > b.bmax[1] { -1i8 } else { 1i8 },
                if b.bmin[2] > b.bmax[2] { -1i8 } else { 1i8 },
            ];
            let inverted = crate::mod_models::is_box_inverted(b.bmin, b.bmax);
            for (tc, ax, sg, is_back) in [(t_en, en_ax, en_sg, false), (t_ex, ex_ax, ex_sg, true)] {
                if inverted && !is_back {
                    continue;
                }
                if tc < 0.0 {
                    continue;
                }
                let fidx = face_from_axis_sign(ax, sg * axis_flip[ax as usize]);
                let bf = b.faces[fidx];
                if !bf.present {
                    continue;
                }
                let hp_l = [
                    ro_l[0] + rd_l[0] * tc,
                    ro_l[1] + rd_l[1] * tc,
                    ro_l[2] + rd_l[2] * tc,
                ];
                let (s, t) = local_box_st(fidx, hp_l, b.bmin, b.bmax);
                let uv = crate::mod_models::map_face_uv(bf.uv, bf.uv_rot, s, t);
                let tex = palette.sample_tile(bf.tile, uv[0], uv[1]);
                let mut alpha = tex[3] as f32 / 255.0;
                if !vis.transparent {
                    if alpha < 0.08 {
                        continue;
                    }
                    alpha = 1.0;
                } else if vis.is_water {
                    alpha = if is_back { 0.25 } else { 0.60 };
                } else {
                    if alpha < 0.08 {
                        continue;
                    }
                    if is_back {
                        alpha *= 0.35;
                    }
                }
                let mut n_l = crate::mod_models::box_face_normal(fidx, b.bmin, b.bmax);
                if is_back && !inverted {
                    n_l = [-n_l[0], -n_l[1], -n_l[2]];
                }
                let n_w = if b.has_rot {
                    crate::mod_models::mat3_vec(b.rot, n_l)
                } else {
                    n_l
                };
                let (dom_ax, dom_sg) = dominant_axis_sign(n_w);
                let tint_c = if bf.tint {
                    2
                } else {
                    camera_tint_code(&vis.base_name)
                };
                let base_rgb = apply_camera_tint_cpu(
                    [
                        tex[0] as f32 / 255.0,
                        tex[1] as f32 / 255.0,
                        tex[2] as f32 / 255.0,
                    ],
                    tint_c,
                    dom_ax,
                    dom_sg,
                );
                let sh = preview_face_shade(n_w, vis.emissive);
                hits.push((
                    tc,
                    [base_rgb[0] * sh, base_rgb[1] * sh, base_rgb[2] * sh],
                    alpha,
                ));
            }
        }
    } else if vis.shape == BlockShape::CrossPlant {
        // Authentic 3D crossed diagonal X-planes (x = z and x + z = 1) for flowers, grass, saplings, ferns!
        let planes = [(1.0f32, -1.0f32, 0.0f32), (1.0f32, 1.0f32, 1.0f32)];
        for (a, b_coef, rhs) in planes {
            let denom = a * rd[0] + b_coef * rd[2];
            if denom.abs() < 1e-6 {
                continue;
            }
            let tc = (rhs - (a * ro[0] + b_coef * ro[2])) / denom;
            if tc < 0.0 {
                continue;
            }
            let hx = ro[0] + rd[0] * tc;
            let hy = ro[1] + rd[1] * tc;
            let hz = ro[2] + rd[2] * tc;
            if hx < 0.08 || hx > 0.92 || hz < 0.08 || hz > 0.92 || hy < 0.0 || hy > 1.0 {
                continue;
            }
            let u = ((hx - 0.08) / 0.84).clamp(0.0, 0.9999);
            let v = (1.0 - hy).clamp(0.0, 0.9999);
            let tex = palette.sample_tile(vis.side_tile, u, v);
            if tex[3] < 24 {
                continue;
            }
            let tint_c = camera_tint_code(&vis.base_name);
            let base_rgb = apply_camera_tint_cpu(
                [
                    tex[0] as f32 / 255.0,
                    tex[1] as f32 / 255.0,
                    tex[2] as f32 / 255.0,
                ],
                tint_c,
                2,
                1,
            );
            let sh = if vis.emissive { 1.04 } else { 0.92 };
            hits.push((
                tc,
                [base_rgb[0] * sh, base_rgb[1] * sh, base_rgb[2] * sh],
                1.0,
            ));
        }
    } else {
        let mut box_list: Vec<[f32; 6]> = Vec::new();
        if vis.shape == BlockShape::FullCube {
            box_list.push([0.0, 0.0, 0.0, 1.0, 1.0, 1.0]);
        } else {
            let (boxes, n_boxes) = build_sub_boxes(vis.shape, false, false, false, false);
            box_list.extend_from_slice(&boxes[..n_boxes]);
        }
        for b in &box_list {
            let bmin = [b[0], b[1], b[2]];
            let bmax = [b[3], b[4], b[5]];
            let Some((t_en, en_ax, en_sg, t_ex, ex_ax, ex_sg)) =
                intersect_aabb_both(ro, rd, bmin, bmax)
            else {
                continue;
            };
            for (tc, ax, sg, is_back) in [(t_en, en_ax, en_sg, false), (t_ex, ex_ax, ex_sg, true)] {
                if tc < 0.0 {
                    continue;
                }
                let hx = (ro[0] + rd[0] * tc).clamp(0.0, 0.9999);
                let hy = (ro[1] + rd[1] * tc).clamp(0.0, 0.9999);
                let hz = (ro[2] + rd[2] * tc).clamp(0.0, 0.9999);
                let (tile, u, v, n) = match ax {
                    1 => {
                        if sg < 0 {
                            (vis.bottom_tile, hx, hz, [0.0, -1.0, 0.0])
                        } else {
                            (vis.top_tile, hx, hz, [0.0, 1.0, 0.0])
                        }
                    }
                    0 => (vis.side_tile, hz, 1.0 - hy, [sg as f32, 0.0, 0.0]),
                    _ => (vis.side_tile, hx, 1.0 - hy, [0.0, 0.0, sg as f32]),
                };
                let tex = palette.sample_tile(tile, u, v);
                let mut alpha = tex[3] as f32 / 255.0;
                if !vis.transparent {
                    if alpha < 0.08 {
                        continue;
                    }
                    alpha = 1.0;
                } else if vis.is_water {
                    alpha = if is_back { 0.22 } else { 0.60 };
                } else {
                    if alpha < 0.08 {
                        continue;
                    }
                    if is_back {
                        alpha *= 0.32;
                    }
                }
                let eff_n = if is_back { [-n[0], -n[1], -n[2]] } else { n };
                let tint_c = camera_tint_code(&vis.base_name);
                let base_rgb = apply_camera_tint_cpu(
                    [
                        tex[0] as f32 / 255.0,
                        tex[1] as f32 / 255.0,
                        tex[2] as f32 / 255.0,
                    ],
                    tint_c,
                    ax,
                    sg,
                );
                let sh = preview_face_shade(eff_n, vis.emissive);
                hits.push((
                    tc,
                    [base_rgb[0] * sh, base_rgb[1] * sh, base_rgb[2] * sh],
                    alpha,
                ));
            }
        }
    }

    if hits.is_empty() {
        return [0.0, 0.0, 0.0, 0.0];
    }
    hits.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    let mut acc_rgb = [0.0f32; 3];
    let mut acc_a = 0.0f32;
    for (_, col, a) in hits {
        let rem = 1.0 - acc_a;
        acc_rgb[0] += col[0] * a * rem;
        acc_rgb[1] += col[1] * a * rem;
        acc_rgb[2] += col[2] * a * rem;
        acc_a += a * rem;
        if acc_a >= 0.995 {
            break;
        }
    }
    [acc_rgb[0], acc_rgb[1], acc_rgb[2], acc_a.clamp(0.0, 1.0)]
}

pub(super) fn render_single_block_tile_rgba(
    palette: &crate::palette::Palette,
    vis_opt: Option<&crate::palette::BlockVisual>,
    state_flags: (bool, bool),
    tile_size: u32,
    view_from_dir: [f32; 3],
    ortho: bool,
    ssaa: u32,
) -> Vec<u8> {
    let (is_air, is_missing) = state_flags;
    let sz = tile_size.clamp(64, 512);
    if is_air {
        return vec![0u8; (sz * sz * 4) as usize];
    }
    let (bmin, bmax) = match vis_opt {
        Some(v) if !is_missing => compute_preview_framing_aabb(v),
        _ => ([0.0, 0.0, 0.0], [1.0, 1.0, 1.0]),
    };
    let center = [
        (bmin[0] + bmax[0]) * 0.5,
        (bmin[1] + bmax[1]) * 0.5,
        (bmin[2] + bmax[2]) * 0.5,
    ];
    let vl = (view_from_dir[0] * view_from_dir[0]
        + view_from_dir[1] * view_from_dir[1]
        + view_from_dir[2] * view_from_dir[2])
        .sqrt()
        .max(1e-5);
    let vdir = [
        view_from_dir[0] / vl,
        view_from_dir[1] / vl,
        view_from_dir[2] / vl,
    ];
    let fwd = [-vdir[0], -vdir[1], -vdir[2]];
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

    let mut max_proj = 0.75f32;
    let mut radius = 0.866f32;
    for ix in 0..2 {
        for iy in 0..2 {
            for iz in 0..2 {
                let d = [
                    (if ix == 0 { bmin[0] } else { bmax[0] }) - center[0],
                    (if iy == 0 { bmin[1] } else { bmax[1] }) - center[1],
                    (if iz == 0 { bmin[2] } else { bmax[2] }) - center[2],
                ];
                let px = (d[0] * right[0] + d[1] * right[1] + d[2] * right[2]).abs();
                let py = (d[0] * up[0] + d[1] * up[1] + d[2] * up[2]).abs();
                max_proj = max_proj.max(px).max(py);
                radius = radius.max((d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt());
            }
        }
    }
    let half_ext = max_proj * 1.12;
    let cam_dist = if ortho {
        radius * 4.0 + 3.0
    } else {
        let half_fov_rad = (32.0f32.to_radians()) * 0.5;
        (radius / half_fov_rad.sin()) * 1.15
    };
    let persp_half = (32.0f32.to_radians() * 0.5).tan();
    let cam = [
        center[0] + vdir[0] * cam_dist,
        center[1] + vdir[1] * cam_dist,
        center[2] + vdir[2] * cam_dist,
    ];

    const RGSS_2X: &[(f32, f32)] = &[
        (-0.25, -0.375),
        (0.375, -0.25),
        (-0.375, 0.25),
        (0.25, 0.375),
    ];
    const SINGLE_1X: &[(f32, f32)] = &[(0.0, 0.0)];
    let taps = if ssaa >= 2 { RGSS_2X } else { SINGLE_1X };
    let inv_taps = 1.0 / taps.len() as f32;

    let rows: Vec<Vec<[u8; 4]>> = (0..sz)
        .into_par_iter()
        .map(|py| {
            let mut row = Vec::with_capacity(sz as usize);
            for px in 0..sz {
                let mut sum = [0.0f32; 4];
                for &(ox, oy) in taps {
                    let ndc_x = 2.0 * ((px as f32 + 0.5 + ox) / sz as f32) - 1.0;
                    let ndc_y = 1.0 - 2.0 * ((py as f32 + 0.5 + oy) / sz as f32);
                    let (ro, rd) = if ortho {
                        let o = [
                            cam[0] + right[0] * (ndc_x * half_ext) + up[0] * (ndc_y * half_ext),
                            cam[1] + right[1] * (ndc_x * half_ext) + up[1] * (ndc_y * half_ext),
                            cam[2] + right[2] * (ndc_x * half_ext) + up[2] * (ndc_y * half_ext),
                        ];
                        (o, fwd)
                    } else {
                        let dx =
                            fwd[0] + right[0] * (ndc_x * persp_half) + up[0] * (ndc_y * persp_half);
                        let dy =
                            fwd[1] + right[1] * (ndc_x * persp_half) + up[1] * (ndc_y * persp_half);
                        let dz =
                            fwd[2] + right[2] * (ndc_x * persp_half) + up[2] * (ndc_y * persp_half);
                        let dl = (dx * dx + dy * dy + dz * dz).sqrt().max(1e-6);
                        (cam, [dx / dl, dy / dl, dz / dl])
                    };
                    let s = eval_single_block_ray(palette, vis_opt, is_air, is_missing, ro, rd);
                    sum[0] += s[0];
                    sum[1] += s[1];
                    sum[2] += s[2];
                    sum[3] += s[3];
                }
                let a = (sum[3] * inv_taps).clamp(0.0, 1.0);
                if a <= 0.001 {
                    row.push([0, 0, 0, 0]);
                } else {
                    let inv_a = 1.0 / a;
                    let r = ((sum[0] * inv_taps * inv_a).clamp(0.0, 1.0) * 255.0).round() as u8;
                    let g = ((sum[1] * inv_taps * inv_a).clamp(0.0, 1.0) * 255.0).round() as u8;
                    let b = ((sum[2] * inv_taps * inv_a).clamp(0.0, 1.0) * 255.0).round() as u8;
                    let a8 = (a * 255.0).round() as u8;
                    row.push([r, g, b, a8]);
                }
            }
            row
        })
        .collect();

    let mut out = Vec::with_capacity((sz * sz * 4) as usize);
    for row in rows {
        for px in row {
            out.extend_from_slice(&px);
        }
    }
    out
}

/// Render 1..=32 vanilla or modded block states into razor-sharp transparent-background PNGs using
/// the world's active Palette (all loaded Mod JARs, 3D `BakedBlockModel` JSON geometry, and HD Resource Packs).
pub fn render_block_states_preview(
    world: &World,
    specs: &[(String, String)], // (display_input_label, block_spec_string)
    tile_size: u32,
    yaw_deg: f32,
    pitch_deg: f32,
    cam_dir_override: Option<[f32; 3]>,
    ortho: bool,
) -> Vec<BlockStatePreviewItem> {
    let sz = tile_size.clamp(64, 512);
    let view_from_dir = cam_dir_override.unwrap_or_else(|| {
        let yr = yaw_deg.to_radians();
        let pr = pitch_deg.clamp(-80.0, 80.0).to_radians();
        let cp = pr.cos();
        [cp * yr.sin(), pr.sin(), cp * yr.cos()]
    });

    // Resolve all block specs once on a lightweight cloned Palette (O(1) Arc atlas/models, never mutates live world!)
    let mut scratch = world.empty_with_palette();
    let mut resolved = Vec::with_capacity(specs.len().min(32));
    for (idx, (input_label, raw_spec)) in specs.iter().take(32).enumerate() {
        let (canonical, base, is_air, is_modded, is_known, mod_props) =
            scratch.palette.inspect_block_spec(raw_spec);
        let vis_opt = if is_air || !is_known {
            None
        } else {
            let id = scratch.palette.get_or_insert(&canonical);
            Some(scratch.palette.vis(id).clone())
        };
        resolved.push((
            idx + 1,
            input_label.clone(),
            canonical,
            base,
            is_air,
            is_modded,
            is_known,
            mod_props,
            vis_opt,
        ));
    }

    let palette_ref = &scratch.palette;
    resolved
        .into_par_iter()
        .map(
            |(
                index,
                input_label,
                canonical_spec,
                base_name,
                is_air,
                is_modded,
                is_known,
                properties,
                vis_opt,
            )| {
                let is_missing = !is_air && !is_known;
                let rgba = render_single_block_tile_rgba(
                    palette_ref,
                    vis_opt.as_ref(),
                    (is_air, is_missing),
                    sz,
                    view_from_dir,
                    ortho,
                    2,
                );
                let mut png = Vec::new();
                if let Some(img) = ImageBuffer::<Rgba<u8>, Vec<u8>>::from_raw(sz, sz, rgba.clone())
                {
                    let _ = img.write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png);
                }
                let (has_custom_model, box_count, shape_name, rgb, transparent, emissive) =
                    match vis_opt {
                        Some(ref v) => {
                            let (hc, bc) = match &v.baked_model {
                                Some(bm) => (true, bm.boxes.len()),
                                None => (
                                    false,
                                    if v.shape == BlockShape::FullCube {
                                        1
                                    } else {
                                        build_sub_boxes(v.shape, false, false, false, false).1
                                    },
                                ),
                            };
                            (
                                hc,
                                bc,
                                block_shape_label(v.shape).to_string(),
                                v.rgb,
                                v.transparent,
                                v.emissive,
                            )
                        }
                        None => (
                            false,
                            0,
                            if is_air {
                                "air".to_string()
                            } else {
                                "missing".to_string()
                            },
                            if is_air { [0, 0, 0] } else { [248, 0, 245] },
                            is_air,
                            false,
                        ),
                    };
                BlockStatePreviewItem {
                    index,
                    input_label,
                    canonical_spec,
                    base_name,
                    is_air,
                    is_modded,
                    is_known,
                    has_custom_model,
                    box_count,
                    shape_name,
                    rgb,
                    transparent,
                    emissive,
                    properties,
                    tile_size: sz,
                    rgba,
                    png,
                }
            },
        )
        .collect()
}

pub(super) fn draw_ascii_5x7(
    buf: &mut ImageBuffer<Rgba<u8>, Vec<u8>>,
    x0: i32,
    y0: i32,
    text: &str,
    scale: i32,
    color: [u8; 3],
) {
    let bw = buf.width() as i32;
    let bh = buf.height() as i32;
    let mut cx = x0;
    for ch in text.chars() {
        let rows = glyph_5x7(ch);
        for (ry, bits) in rows.iter().enumerate() {
            for rx in 0..5 {
                if (bits & (1 << (4 - rx))) != 0 {
                    for sy in 0..scale {
                        for sx in 0..scale {
                            let px = cx + rx * scale + sx;
                            let py = y0 + (ry as i32) * scale + sy;
                            if px >= 0 && py >= 0 && px < bw && py < bh {
                                buf.put_pixel(
                                    px as u32,
                                    py as u32,
                                    Rgba([color[0], color[1], color[2], 255]),
                                );
                            }
                        }
                    }
                }
            }
        }
        cx += 6 * scale;
    }
}

pub(super) fn truncate_ascii(s: &str, max_chars: usize) -> String {
    let clean: String = s
        .chars()
        .map(|c| if c.is_ascii() { c } else { '?' })
        .collect();
    if clean.len() <= max_chars {
        clean
    } else if max_chars > 2 {
        format!("{}..", &clean[..max_chars - 2])
    } else {
        clean[..max_chars].to_string()
    }
}

/// Compose 1..=32 transparent block-state preview tiles into a crisp labeled Contact Sheet PNG
/// for ultra-token-efficient AI multimodal visual selection before building!
pub fn compose_block_states_contact_sheet(
    items: &[BlockStatePreviewItem],
    yaw_deg: f32,
    pitch_deg: f32,
    ortho: bool,
) -> Vec<u8> {
    if items.is_empty() {
        return Vec::new();
    }
    let tile_sz = items[0].tile_size;
    let cols = items.len().min(4) as u32;
    let rows = (items.len() as u32).div_ceil(cols);
    let pad = 8u32;
    let header_h = 34u32;
    let caption_h = 34u32;
    let cell_w = tile_sz;
    let cell_h = tile_sz + caption_h;
    let out_w = pad + cols * (cell_w + pad);
    let out_h = header_h + pad + rows * (cell_h + pad);

    let mut img = ImageBuffer::from_pixel(out_w, out_h, Rgba([11, 15, 23, 255]));

    // Header bar
    for y in 0..header_h {
        for x in 0..out_w {
            img.put_pixel(x, y, Rgba([17, 24, 39, 255]));
        }
    }
    for x in 0..out_w {
        img.put_pixel(x, header_h - 1, Rgba([38, 52, 74, 255]));
    }
    let header_txt = format!(
        "OURANIX BLOCK PREVIEW ({} STATES) | {} YAW:{:.0} PITCH:{:.0}",
        items.len(),
        if ortho { "ISO-ORTHO" } else { "PERSP" },
        yaw_deg,
        pitch_deg
    );
    draw_ascii_5x7(
        &mut img,
        12,
        11,
        &header_txt,
        2.min(((out_w / 320).max(1)) as i32),
        [226, 232, 240],
    );

    for (i, item) in items.iter().enumerate() {
        let col = (i as u32) % cols;
        let row = (i as u32) / cols;
        let x0 = pad + col * (cell_w + pad);
        let y0 = header_h + pad + row * (cell_h + pad);

        // Subtle dark checkerboard behind transparent block tile so white/glass/cutout edges stand out cleanly
        for ty in 0..tile_sz {
            for tx in 0..tile_sz {
                let chk = (((tx / 16) + (ty / 16)) & 1) == 0;
                let bg = if chk { [25u8, 30, 41] } else { [33u8, 39, 53] };
                let src_idx = ((ty * tile_sz + tx) * 4) as usize;
                let (sr, sg, sb, sa) = if src_idx + 3 < item.rgba.len() {
                    (
                        item.rgba[src_idx],
                        item.rgba[src_idx + 1],
                        item.rgba[src_idx + 2],
                        item.rgba[src_idx + 3],
                    )
                } else {
                    (0, 0, 0, 0)
                };
                let a = sa as f32 / 255.0;
                let r = (sr as f32 * a + bg[0] as f32 * (1.0 - a))
                    .round()
                    .clamp(0.0, 255.0) as u8;
                let g = (sg as f32 * a + bg[1] as f32 * (1.0 - a))
                    .round()
                    .clamp(0.0, 255.0) as u8;
                let b = (sb as f32 * a + bg[2] as f32 * (1.0 - a))
                    .round()
                    .clamp(0.0, 255.0) as u8;
                img.put_pixel(x0 + tx, y0 + ty, Rgba([r, g, b, 255]));
            }
        }

        // Caption bar below tile
        for cy in 0..caption_h {
            for cx in 0..cell_w {
                img.put_pixel(x0 + cx, y0 + tile_sz + cy, Rgba([15, 20, 31, 255]));
            }
        }

        // 1px border around cell
        let border_col = if !item.is_known {
            Rgba([239, 68, 68, 255])
        } else if item.is_modded {
            Rgba([217, 159, 36, 255])
        } else {
            Rgba([45, 58, 82, 255])
        };
        for cx in 0..cell_w {
            img.put_pixel(x0 + cx, y0, border_col);
            img.put_pixel(x0 + cx, y0 + cell_h - 1, border_col);
        }
        for cy in 0..cell_h {
            img.put_pixel(x0, y0 + cy, border_col);
            img.put_pixel(x0 + cell_w - 1, y0 + cy, border_col);
        }

        // Top-left index badge (#1..#32)
        let idx_tag = format!("#{}", item.index);
        let idx_fg = if !item.is_known {
            [252, 165, 165]
        } else if item.is_air {
            [148, 163, 184]
        } else if item.is_modded {
            [253, 224, 71]
        } else {
            [125, 211, 252]
        };
        crate::vision::draw_text_badge(
            &mut img,
            [(x0 + 6) as i32, (y0 + 6) as i32],
            &idx_tag,
            1,
            idx_fg,
            [10, 14, 24],
            0.86,
        );

        // Top-right trait badge (MISSING / AIR / MOD 3D / MOD)
        let trait_tag = if !item.is_known {
            Some(("MISSING", [254, 202, 202], [127, 29, 29]))
        } else if item.is_air {
            Some(("AIR", [203, 213, 225], [30, 41, 59]))
        } else if item.is_modded && item.has_custom_model {
            Some(("MOD 3D", [254, 240, 138], [92, 60, 12]))
        } else if item.is_modded {
            Some(("MOD", [254, 240, 138], [72, 48, 12]))
        } else {
            None
        };
        if let Some((tt, tfg, tbg)) = trait_tag {
            let tw = (tt.len() as u32) * 6 + 10;
            if cell_w > tw + 8 {
                crate::vision::draw_text_badge(
                    &mut img,
                    [(x0 + cell_w - tw - 6) as i32, (y0 + 6) as i32],
                    tt,
                    1,
                    tfg,
                    tbg,
                    0.88,
                );
            }
        }

        // 2-line bottom caption: line 1 = block ID (strip minecraft: for readability), line 2 = properties or shape
        let (id_part, props_part) = match item.canonical_spec.find('[') {
            Some(pos) => (
                &item.canonical_spec[..pos],
                item.canonical_spec[pos + 1..].trim_end_matches(']'),
            ),
            None => (item.canonical_spec.as_str(), ""),
        };
        let short_id = id_part.strip_prefix("minecraft:").unwrap_or(id_part);
        let max_ch = ((cell_w.saturating_sub(12)) / 6).max(8) as usize;
        let line1 = truncate_ascii(short_id, max_ch);
        let line2_raw = if !item.is_known {
            "NOT LOADED / UNKNOWN".to_string()
        } else if !props_part.is_empty() {
            props_part.to_string()
        } else if item.has_custom_model {
            format!("{} ({} boxes)", item.shape_name, item.box_count)
        } else {
            item.shape_name.clone()
        };
        let line2 = truncate_ascii(&line2_raw, max_ch);
        draw_ascii_5x7(
            &mut img,
            (x0 + 6) as i32,
            (y0 + tile_sz + 6) as i32,
            &line1,
            1,
            [241, 245, 249],
        );
        let l2_col = if !item.is_known {
            [248, 113, 113]
        } else {
            [148, 163, 184]
        };
        draw_ascii_5x7(
            &mut img,
            (x0 + 6) as i32,
            (y0 + tile_sz + 19) as i32,
            &line2,
            1,
            l2_col,
        );
    }

    let mut out = Vec::new();
    let _ = img.write_to(&mut Cursor::new(&mut out), image::ImageFormat::Png);
    out
}
