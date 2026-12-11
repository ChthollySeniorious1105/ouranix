// Copyright (c) 2026 Ouranix Contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Programmable architectural geometry & SDF library for `ouranix_eval_sculpt` (Rhai sandbox).
//!
//! Lets capable models write arbitrary custom architecture directly in code instead of being
//! boxed inside fixed preset primitives:
//! - Orientation-aware symmetry & patterning (`mirror_x`, `mirror_z`, `mirror_xz`, `radial_set`, `repeat_linear`)
//! - 3D cubic Bézier curves & swept tubes (`bezier3`, `bezier_tube`)
//! - Polygonal floor/roof fills (`polygon_fill`)
//! - Solid & hollow surfaces of revolution (`revolve`, `hollow_revolve`)
//! - Tapered & twisted architectural lofts (`loft_y`)
//! - Exact 3D SDF & smooth boolean operators (`sd_box`, `sd_sphere`, `sd_cylinder`, `sd_torus`, `sd_capsule`, `smin`, `smax`)

use super::rhai_sculpt::{MAX_SCRIPT_EST_BLOCKS, ScriptCmd, ScriptState};
use ouranix_io::codecs::transform_block_spec;
use parking_lot::Mutex;
use rhai::{Array, Dynamic, Engine};
use std::f64::consts::TAU;
use std::sync::Arc;

#[inline]
fn dyn_f64(v: Dynamic) -> f64 {
    if let Ok(f) = v.as_float() {
        f
    } else if let Ok(i) = v.as_int() {
        i as f64
    } else {
        0.0
    }
}

#[inline]
fn dyn_i32(v: Dynamic) -> i32 {
    if let Ok(i) = v.as_int() {
        i as i32
    } else if let Ok(f) = v.as_float() {
        f.round() as i32
    } else {
        0
    }
}

#[inline]
fn push_set(g: &mut ScriptState, x: i32, y: i32, z: i32, blk: String) -> bool {
    if g.est_blocks >= MAX_SCRIPT_EST_BLOCKS {
        g.aborted = Some("Exceeded max 4M blocks budget in eval_sculpt".into());
        return false;
    }
    g.est_blocks += 1;
    if g.overlay.len() <= 250_000 {
        g.overlay.insert((x, y, z), blk.clone());
    }
    g.cmds.push(ScriptCmd::Set(x, y, z, blk));
    true
}

fn parse_pairs_2d(arr: &Array) -> Vec<(f64, f64)> {
    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        if let Ok(sub) = item.clone().into_array()
            && sub.len() >= 2
        {
            out.push((dyn_f64(sub[0].clone()), dyn_f64(sub[1].clone())));
        }
    }
    out
}

pub(super) fn register_arch_geometry_fns(engine: &mut Engine, state: Arc<Mutex<ScriptState>>) {
    // -------------------------------------------------------------------------
    // 1. Orientation-aware symmetry & patterning
    // -------------------------------------------------------------------------
    {
        let st = state.clone();
        engine.register_fn(
            "mirror_x",
            move |cx: Dynamic, x: Dynamic, y: Dynamic, z: Dynamic, blk: &str| {
                let mut g = st.lock();
                let (cxi, xi, yi, zi) = (dyn_i32(cx), dyn_i32(x), dyn_i32(y), dyn_i32(z));
                let _ = push_set(&mut g, xi, yi, zi, blk.to_string());
                let mx = 2 * cxi - xi;
                if mx != xi {
                    let flipped = transform_block_spec(blk, 0, true, false);
                    let _ = push_set(&mut g, mx, yi, zi, flipped);
                }
            },
        );
    }
    {
        let st = state.clone();
        engine.register_fn(
            "mirror_z",
            move |cz: Dynamic, x: Dynamic, y: Dynamic, z: Dynamic, blk: &str| {
                let mut g = st.lock();
                let (czi, xi, yi, zi) = (dyn_i32(cz), dyn_i32(x), dyn_i32(y), dyn_i32(z));
                let _ = push_set(&mut g, xi, yi, zi, blk.to_string());
                let mz = 2 * czi - zi;
                if mz != zi {
                    let flipped = transform_block_spec(blk, 0, false, true);
                    let _ = push_set(&mut g, xi, yi, mz, flipped);
                }
            },
        );
    }
    {
        let st = state.clone();
        engine.register_fn(
            "mirror_xz",
            move |cx: Dynamic, cz: Dynamic, x: Dynamic, y: Dynamic, z: Dynamic, blk: &str| {
                let mut g = st.lock();
                let (cxi, czi) = (dyn_i32(cx), dyn_i32(cz));
                let (xi, yi, zi) = (dyn_i32(x), dyn_i32(y), dyn_i32(z));
                let mx = 2 * cxi - xi;
                let mz = 2 * czi - zi;
                let _ = push_set(&mut g, xi, yi, zi, blk.to_string());
                if mx != xi {
                    let _ = push_set(
                        &mut g,
                        mx,
                        yi,
                        zi,
                        transform_block_spec(blk, 0, true, false),
                    );
                }
                if mz != zi {
                    let _ = push_set(
                        &mut g,
                        xi,
                        yi,
                        mz,
                        transform_block_spec(blk, 0, false, true),
                    );
                }
                if mx != xi && mz != zi {
                    let _ = push_set(&mut g, mx, yi, mz, transform_block_spec(blk, 0, true, true));
                }
            },
        );
    }
    {
        let st = state.clone();
        engine.register_fn(
            "radial_set",
            move |cx: Dynamic,
                  cz: Dynamic,
                  count: i64,
                  x: Dynamic,
                  y: Dynamic,
                  z: Dynamic,
                  blk: &str| {
                let mut g = st.lock();
                let n = count.clamp(1, 64) as usize;
                let (cxf, czf) = (dyn_f64(cx), dyn_f64(cz));
                let (xf, yi, zf) = (dyn_f64(x), dyn_i32(y), dyn_f64(z));
                let dx = xf - cxf;
                let dz = zf - czf;
                for k in 0..n {
                    let ang = TAU * (k as f64) / (n as f64);
                    let (sa, ca) = ang.sin_cos();
                    let rx = (cxf + dx * ca - dz * sa).round() as i32;
                    let rz = (czf + dx * sa + dz * ca).round() as i32;
                    let spec = if n == 4 {
                        transform_block_spec(blk, k as i32, false, false)
                    } else if n == 2 && k == 1 {
                        transform_block_spec(blk, 2, false, false)
                    } else {
                        blk.to_string()
                    };
                    if !push_set(&mut g, rx, yi, rz, spec) {
                        return;
                    }
                }
            },
        );
    }
    {
        let st = state.clone();
        engine.register_fn(
            "repeat_linear",
            move |x0: Dynamic,
                  y0: Dynamic,
                  z0: Dynamic,
                  dx: Dynamic,
                  dy: Dynamic,
                  dz: Dynamic,
                  count: i64,
                  blk: &str| {
                let mut g = st.lock();
                let n = count.clamp(1, 512) as i32;
                let (x0i, y0i, z0i) = (dyn_i32(x0), dyn_i32(y0), dyn_i32(z0));
                let (dxi, dyi, dzi) = (dyn_i32(dx), dyn_i32(dy), dyn_i32(dz));
                for i in 0..n {
                    if !push_set(
                        &mut g,
                        x0i + dxi * i,
                        y0i + dyi * i,
                        z0i + dzi * i,
                        blk.to_string(),
                    ) {
                        return;
                    }
                }
            },
        );
    }

    // -------------------------------------------------------------------------
    // 2. 3D Cubic Bézier Curves & Swept Tubes
    // -------------------------------------------------------------------------
    {
        let st = state.clone();
        engine.register_fn(
            "bezier3",
            move |p0: Array, p1: Array, p2: Array, p3: Array, steps: i64, blk: &str| {
                if p0.len() < 3 || p1.len() < 3 || p2.len() < 3 || p3.len() < 3 {
                    return;
                }
                let mut g = st.lock();
                let n = steps.clamp(2, 2000) as usize;
                let pts = [
                    (
                        dyn_f64(p0[0].clone()),
                        dyn_f64(p0[1].clone()),
                        dyn_f64(p0[2].clone()),
                    ),
                    (
                        dyn_f64(p1[0].clone()),
                        dyn_f64(p1[1].clone()),
                        dyn_f64(p1[2].clone()),
                    ),
                    (
                        dyn_f64(p2[0].clone()),
                        dyn_f64(p2[1].clone()),
                        dyn_f64(p2[2].clone()),
                    ),
                    (
                        dyn_f64(p3[0].clone()),
                        dyn_f64(p3[1].clone()),
                        dyn_f64(p3[2].clone()),
                    ),
                ];
                let mut last: Option<(i32, i32, i32)> = None;
                for i in 0..=n {
                    let t = (i as f64) / (n as f64);
                    let u = 1.0 - t;
                    let w0 = u * u * u;
                    let w1 = 3.0 * u * u * t;
                    let w2 = 3.0 * u * t * t;
                    let w3 = t * t * t;
                    let px = (w0 * pts[0].0 + w1 * pts[1].0 + w2 * pts[2].0 + w3 * pts[3].0).round()
                        as i32;
                    let py = (w0 * pts[0].1 + w1 * pts[1].1 + w2 * pts[2].1 + w3 * pts[3].1).round()
                        as i32;
                    let pz = (w0 * pts[0].2 + w1 * pts[1].2 + w2 * pts[2].2 + w3 * pts[3].2).round()
                        as i32;
                    if last != Some((px, py, pz)) {
                        if !push_set(&mut g, px, py, pz, blk.to_string()) {
                            return;
                        }
                        last = Some((px, py, pz));
                    }
                }
            },
        );
    }
    {
        let st = state.clone();
        engine.register_fn(
            "bezier_tube",
            move |p0: Array,
                  p1: Array,
                  p2: Array,
                  p3: Array,
                  radius: Dynamic,
                  steps: i64,
                  blk: &str| {
                if p0.len() < 3 || p1.len() < 3 || p2.len() < 3 || p3.len() < 3 {
                    return;
                }
                let mut g = st.lock();
                let r = dyn_f64(radius).clamp(0.0, 12.0);
                let ri = r.ceil() as i32;
                let r2 = r * r + 0.15;
                let n = steps.clamp(2, 1500) as usize;
                let pts = [
                    (
                        dyn_f64(p0[0].clone()),
                        dyn_f64(p0[1].clone()),
                        dyn_f64(p0[2].clone()),
                    ),
                    (
                        dyn_f64(p1[0].clone()),
                        dyn_f64(p1[1].clone()),
                        dyn_f64(p1[2].clone()),
                    ),
                    (
                        dyn_f64(p2[0].clone()),
                        dyn_f64(p2[1].clone()),
                        dyn_f64(p2[2].clone()),
                    ),
                    (
                        dyn_f64(p3[0].clone()),
                        dyn_f64(p3[1].clone()),
                        dyn_f64(p3[2].clone()),
                    ),
                ];
                let mut seen: std::collections::HashSet<(i32, i32, i32)> =
                    std::collections::HashSet::new();
                for i in 0..=n {
                    let t = (i as f64) / (n as f64);
                    let u = 1.0 - t;
                    let w0 = u * u * u;
                    let w1 = 3.0 * u * u * t;
                    let w2 = 3.0 * u * t * t;
                    let w3 = t * t * t;
                    let cx = (w0 * pts[0].0 + w1 * pts[1].0 + w2 * pts[2].0 + w3 * pts[3].0).round()
                        as i32;
                    let cy = (w0 * pts[0].1 + w1 * pts[1].1 + w2 * pts[2].1 + w3 * pts[3].1).round()
                        as i32;
                    let cz = (w0 * pts[0].2 + w1 * pts[1].2 + w2 * pts[2].2 + w3 * pts[3].2).round()
                        as i32;
                    for ox in -ri..=ri {
                        for oy in -ri..=ri {
                            for oz in -ri..=ri {
                                if ((ox * ox + oy * oy + oz * oz) as f64) <= r2
                                    && seen.insert((cx + ox, cy + oy, cz + oz))
                                    && !push_set(&mut g, cx + ox, cy + oy, cz + oz, blk.to_string())
                                {
                                    return;
                                }
                            }
                        }
                    }
                }
            },
        );
    }

    // -------------------------------------------------------------------------
    // 3. Polygonal Floor / Roof Fill (`polygon_fill`)
    // -------------------------------------------------------------------------
    {
        let st = state.clone();
        engine.register_fn("polygon_fill", move |y: Dynamic, pts: Array, blk: &str| {
            let poly = parse_pairs_2d(&pts);
            if poly.len() < 3 {
                return;
            }
            let yi = dyn_i32(y);
            let mut min_x = f64::INFINITY;
            let mut max_x = f64::NEG_INFINITY;
            let mut min_z = f64::INFINITY;
            let mut max_z = f64::NEG_INFINITY;
            for &(px, pz) in &poly {
                min_x = min_x.min(px);
                max_x = max_x.max(px);
                min_z = min_z.min(pz);
                max_z = max_z.max(pz);
            }
            let x0 = min_x.floor() as i32;
            let x1 = max_x.ceil() as i32;
            let z0 = min_z.floor() as i32;
            let z1 = max_z.ceil() as i32;
            if ((x1 - x0 + 1) as i64) * ((z1 - z0 + 1) as i64) > 250_000 {
                let mut g = st.lock();
                g.aborted = Some("polygon_fill() bounding area exceeds 250,000 blocks".into());
                return;
            }
            let mut g = st.lock();
            let n = poly.len();
            for z in z0..=z1 {
                let zc = (z as f64) + 0.001;
                for x in x0..=x1 {
                    let xc = (x as f64) + 0.001;
                    // Ray-casting point-in-polygon + boundary proximity check
                    let mut inside = false;
                    let mut on_edge = false;
                    let mut j = n - 1;
                    for i in 0..n {
                        let (xi, zi) = poly[i];
                        let (xj, zj) = poly[j];
                        let edx = xj - xi;
                        let edz = zj - zi;
                        let len2 = edx * edx + edz * edz;
                        if len2 > 1e-9 {
                            let t = (((xc - xi) * edx + (zc - zi) * edz) / len2).clamp(0.0, 1.0);
                            let dist2 =
                                (xc - (xi + t * edx)).powi(2) + (zc - (zi + t * edz)).powi(2);
                            if dist2 <= 0.36 {
                                on_edge = true;
                                break;
                            }
                        }
                        if ((zi > zc) != (zj > zc))
                            && (xc < (xj - xi) * (zc - zi) / (zj - zi + 1e-12) + xi)
                        {
                            inside = !inside;
                        }
                        j = i;
                    }
                    if (inside || on_edge) && !push_set(&mut g, x, yi, z, blk.to_string()) {
                        return;
                    }
                }
            }
        });
    }

    // -------------------------------------------------------------------------
    // 4. Surfaces of Revolution (`revolve`, `hollow_revolve`) & Twisted Loft (`loft_y`)
    // -------------------------------------------------------------------------
    let emit_revolve = |st: &Arc<Mutex<ScriptState>>,
                        cx: f64,
                        cz: f64,
                        profile: &Array,
                        thickness: Option<f64>,
                        blk: &str| {
        let mut prof = parse_pairs_2d(profile);
        if prof.len() < 2 {
            return;
        }
        prof.sort_by(|a, b| a.0.total_cmp(&b.0));
        let y_min = prof[0].0.floor() as i32;
        let y_max = prof[prof.len() - 1].0.ceil() as i32;
        if (y_max - y_min) > 256 {
            let mut g = st.lock();
            g.aborted = Some("revolve() height exceeds 256 blocks".into());
            return;
        }
        let mut g = st.lock();
        for y in y_min..=y_max {
            let yf = y as f64;
            let mut r = 0.0f64;
            for seg in prof.windows(2) {
                let (y0, r0) = seg[0];
                let (y1, r1) = seg[1];
                if yf >= y0 - 1e-6 && yf <= y1 + 1e-6 {
                    let span = (y1 - y0).abs();
                    let t = if span < 1e-6 {
                        0.0
                    } else {
                        ((yf - y0) / (y1 - y0)).clamp(0.0, 1.0)
                    };
                    r = (r0 + (r1 - r0) * t).clamp(0.0, 96.0);
                    break;
                }
            }
            if r < 0.25 {
                continue;
            }
            let ri = r.ceil() as i32;
            let r2 = (r + 0.25).powi(2);
            let ir2 = thickness
                .map(|th| (r - th.max(0.8)).max(0.0).powi(2))
                .unwrap_or(0.0);
            for dx in -ri..=ri {
                for dz in -ri..=ri {
                    let d2 = (dx * dx + dz * dz) as f64;
                    if d2 <= r2 && (thickness.is_none() || d2 >= ir2 || r <= 1.2) {
                        let wx = (cx + dx as f64).round() as i32;
                        let wz = (cz + dz as f64).round() as i32;
                        if !push_set(&mut g, wx, y, wz, blk.to_string()) {
                            return;
                        }
                    }
                }
            }
        }
    };

    {
        let st = state.clone();
        engine.register_fn(
            "revolve",
            move |cx: Dynamic, cz: Dynamic, profile: Array, blk: &str| {
                emit_revolve(&st, dyn_f64(cx), dyn_f64(cz), &profile, None, blk);
            },
        );
    }
    {
        let st = state.clone();
        engine.register_fn(
            "hollow_revolve",
            move |cx: Dynamic, cz: Dynamic, profile: Array, thickness: Dynamic, blk: &str| {
                emit_revolve(
                    &st,
                    dyn_f64(cx),
                    dyn_f64(cz),
                    &profile,
                    Some(dyn_f64(thickness).clamp(0.8, 16.0)),
                    blk,
                );
            },
        );
    }
    {
        let st = state.clone();
        engine.register_fn(
            "loft_y",
            move |cx: Dynamic,
                  cz: Dynamic,
                  y0: Dynamic,
                  rx0: Dynamic,
                  rz0: Dynamic,
                  y1: Dynamic,
                  rx1: Dynamic,
                  rz1: Dynamic,
                  twist_deg: Dynamic,
                  hollow: bool,
                  blk: &str| {
                let mut g = st.lock();
                let (cxf, czf) = (dyn_f64(cx), dyn_f64(cz));
                let (ya, yb) = (dyn_i32(y0), dyn_i32(y1));
                let (lo, hi) = (ya.min(yb), ya.max(yb));
                if (hi - lo) > 256 {
                    g.aborted = Some("loft_y() height exceeds 256 blocks".into());
                    return;
                }
                let (rxa, rza) = (dyn_f64(rx0).clamp(0.5, 96.0), dyn_f64(rz0).clamp(0.5, 96.0));
                let (rxb, rzb) = (dyn_f64(rx1).clamp(0.5, 96.0), dyn_f64(rz1).clamp(0.5, 96.0));
                let twist_rad = dyn_f64(twist_deg).to_radians();
                let span = ((hi - lo).max(1)) as f64;
                for y in lo..=hi {
                    let t = ((y - lo) as f64) / span;
                    let rx = rxa + (rxb - rxa) * t;
                    let rz = rza + (rzb - rza) * t;
                    let ang = twist_rad * t;
                    let (sa, ca) = ang.sin_cos();
                    let bound = rx.max(rz).ceil() as i32 + 1;
                    for dx in -bound..=bound {
                        for dz in -bound..=bound {
                            let lx = (dx as f64) * ca + (dz as f64) * sa;
                            let lz = -(dx as f64) * sa + (dz as f64) * ca;
                            let v = (lx / rx).powi(2) + (lz / rz).powi(2);
                            let inner_v = if hollow && rx > 1.5 && rz > 1.5 {
                                (lx / (rx - 1.25).max(0.5)).powi(2)
                                    + (lz / (rz - 1.25).max(0.5)).powi(2)
                            } else {
                                2.0
                            };
                            if v <= 1.0 && (!hollow || inner_v >= 1.0) {
                                let wx = (cxf + dx as f64).round() as i32;
                                let wz = (czf + dz as f64).round() as i32;
                                if !push_set(&mut g, wx, y, wz, blk.to_string()) {
                                    return;
                                }
                            }
                        }
                    }
                }
            },
        );
    }

    // -------------------------------------------------------------------------
    // 5. Exact 3D Signed Distance Fields (SDF) & Smooth Booleans
    // -------------------------------------------------------------------------
    engine.register_fn(
        "sd_box",
        |px: Dynamic, py: Dynamic, pz: Dynamic, bx: Dynamic, by: Dynamic, bz: Dynamic| -> f64 {
            let qx = dyn_f64(px).abs() - dyn_f64(bx).abs();
            let qy = dyn_f64(py).abs() - dyn_f64(by).abs();
            let qz = dyn_f64(pz).abs() - dyn_f64(bz).abs();
            let out_len = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2) + qz.max(0.0).powi(2)).sqrt();
            let in_dist = qx.max(qy.max(qz)).min(0.0);
            out_len + in_dist
        },
    );
    engine.register_fn(
        "sd_sphere",
        |px: Dynamic, py: Dynamic, pz: Dynamic, r: Dynamic| -> f64 {
            let (x, y, z) = (dyn_f64(px), dyn_f64(py), dyn_f64(pz));
            (x * x + y * y + z * z).sqrt() - dyn_f64(r)
        },
    );
    engine.register_fn(
        "sd_cylinder",
        |px: Dynamic, py: Dynamic, pz: Dynamic, r: Dynamic, half_h: Dynamic| -> f64 {
            let (x, y, z) = (dyn_f64(px), dyn_f64(py), dyn_f64(pz));
            let dx = (x * x + z * z).sqrt() - dyn_f64(r).abs();
            let dy = y.abs() - dyn_f64(half_h).abs();
            (dx.max(0.0).powi(2) + dy.max(0.0).powi(2)).sqrt() + dx.max(dy).min(0.0)
        },
    );
    engine.register_fn(
        "sd_torus",
        |px: Dynamic, py: Dynamic, pz: Dynamic, major_r: Dynamic, minor_r: Dynamic| -> f64 {
            let (x, y, z) = (dyn_f64(px), dyn_f64(py), dyn_f64(pz));
            let qx = (x * x + z * z).sqrt() - dyn_f64(major_r).abs();
            (qx * qx + y * y).sqrt() - dyn_f64(minor_r).abs()
        },
    );
    engine.register_fn(
        "sd_capsule",
        |px: Dynamic,
         py: Dynamic,
         pz: Dynamic,
         ax: Dynamic,
         ay: Dynamic,
         az: Dynamic,
         bx: Dynamic,
         by: Dynamic,
         bz: Dynamic,
         r: Dynamic|
         -> f64 {
            let (x, y, z) = (dyn_f64(px), dyn_f64(py), dyn_f64(pz));
            let (axf, ayf, azf) = (dyn_f64(ax), dyn_f64(ay), dyn_f64(az));
            let (bxf, byf, bzf) = (dyn_f64(bx), dyn_f64(by), dyn_f64(bz));
            let (pax, pay, paz) = (x - axf, y - ayf, z - azf);
            let (abx, aby, abz) = (bxf - axf, byf - ayf, bzf - azf);
            let ba2 = abx * abx + aby * aby + abz * abz;
            let h = if ba2 < 1e-12 {
                0.0
            } else {
                ((pax * abx + pay * aby + paz * abz) / ba2).clamp(0.0, 1.0)
            };
            let dx = pax - abx * h;
            let dy = pay - aby * h;
            let dz = paz - abz * h;
            (dx * dx + dy * dy + dz * dz).sqrt() - dyn_f64(r).abs()
        },
    );
    engine.register_fn("smin", |a: Dynamic, b: Dynamic, k: Dynamic| -> f64 {
        let (af, bf, kf) = (dyn_f64(a), dyn_f64(b), dyn_f64(k).max(1e-6));
        let h = (kf - (af - bf).abs()).max(0.0) / kf;
        af.min(bf) - h * h * kf * 0.25
    });
    engine.register_fn("smax", |a: Dynamic, b: Dynamic, k: Dynamic| -> f64 {
        let (af, bf, kf) = (dyn_f64(a), dyn_f64(b), dyn_f64(k).max(1e-6));
        let h = (kf - (af - bf).abs()).max(0.0) / kf;
        af.max(bf) + h * h * kf * 0.25
    });
}
