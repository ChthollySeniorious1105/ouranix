use super::{fbm2, fbm3, hash2, j_i32, j_str, ridged2, smoothstep, value_noise2, value_noise3};
use crate::world::{RegionLock, World};
use parking_lot::Mutex;
use rhai::{Dynamic, Engine, EvalAltResult, Scope};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::f32::consts::TAU;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

#[derive(Clone)]
pub(super) enum ScriptCmd {
    Set(i32, i32, i32, String),
    Fill(i32, i32, i32, i32, i32, i32, String),
    Sphere(f32, f32, f32, f32, String, bool),
    Ellipsoid(f32, f32, f32, f32, f32, f32, String, bool),
    Line(f32, f32, f32, f32, f32, f32, f32, String),
    Cylinder(f32, i32, f32, f32, i32, String, bool),
    Cone(f32, i32, f32, f32, f32, i32, String, bool),
    Arch(f32, f32, f32, f32, f32, f32, f32, f32, String),
    GroundDown(i32, i32, i32, String, i32),
    SetBiome(i32, i32, String),
}

pub(super) struct ScriptState {
    pub(super) cmds: Vec<ScriptCmd>,
    pub(super) overlay: HashMap<(i32, i32, i32), String>,
    pub(super) est_blocks: usize,
    pub(super) logs: Vec<String>,
    pub(super) aborted: Option<String>,
}

pub(super) const MAX_SCRIPT_EST_BLOCKS: usize = 4_000_000;

#[derive(Debug, Clone, Serialize)]
pub struct EvalSculptReport {
    pub ok: bool,
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub part_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bounds: Option<[i32; 6]>,
    pub commands_executed: usize,
    pub blocks_written: usize,
    pub dirty_chunks: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resolved_blocks: Option<usize>,
    pub budget_mode: &'static str,
    pub max_operations: u64,
    pub operations_executed: u64,
    pub max_blocks: usize,
    pub timeout_ms: u64,
    pub elapsed_ms: u64,
    pub logs: Vec<String>,
    pub result_value: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subvoxel_stats: Option<crate::subvoxel::SubVoxelCompileStats>,
}

pub fn op_eval_sculpt(
    world_arc: &Arc<crate::lock_order::WorldRwLock<World>>,
    args: &Value,
    caller_agent: Option<&str>,
) -> Result<(EvalSculptReport, HashSet<(i32, i32)>), String> {
    let code = args
        .get("code")
        .or_else(|| args.get("script"))
        .and_then(|v| v.as_str())
        .ok_or("ouranix_eval_sculpt requires 'code' (Rhai script string)")?;
    let label = j_str(args, "label", "rhai_sculpt").to_string();
    let max_ops = args
        .get("max_operations")
        .and_then(|v| v.as_u64())
        .unwrap_or(5_000_000)
        .clamp(1_000, 15_000_000);
    let max_blocks = args
        .get("max_blocks")
        .and_then(|v| v.as_u64())
        .map(|v| (v as usize).clamp(1_000, MAX_SCRIPT_EST_BLOCKS))
        .unwrap_or(MAX_SCRIPT_EST_BLOCKS);
    let deterministic = args
        .get("deterministic")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    // `timeout_ms = 0` (or `deterministic = true` without explicit positive `timeout_ms`) disables
    // wall-clock timeout so benchmark/replay runs depend ONLY on deterministic op & block budgets.
    let raw_timeout = args.get("timeout_ms").and_then(|v| v.as_u64());
    let timeout_ms: u64 = match raw_timeout {
        Some(0) => 0,
        Some(ms) => ms.clamp(20, 60_000),
        None if deterministic => 0,
        None => 15_000,
    };
    let budget_mode: &'static str = if timeout_ms == 0 {
        "deterministic_ops_only"
    } else {
        "ops_and_wall_timeout"
    };
    let max_expr_depth = args
        .get("max_expr_depth")
        .and_then(|v| v.as_u64())
        .unwrap_or(64)
        .clamp(8, 128) as usize;
    let max_fn_expr_depth = args
        .get("max_function_expr_depth")
        .and_then(|v| v.as_u64())
        .unwrap_or(32)
        .clamp(8, 128) as usize;
    let subvoxel_scale = args
        .get("subvoxel_scale")
        .and_then(|v| v.as_i64())
        .map(|v| match v {
            4 => 4i32,
            2 => 2i32,
            _ => 1i32,
        })
        .unwrap_or(1);
    let sv_origin: [i32; 3] = args
        .get("origin")
        .and_then(|v| v.as_array())
        .and_then(|a| {
            if a.len() == 3 {
                Some([
                    a[0].as_i64().unwrap_or(0) as i32,
                    a[1].as_i64().unwrap_or(0) as i32,
                    a[2].as_i64().unwrap_or(0) as i32,
                ])
            } else {
                None
            }
        })
        .unwrap_or([0, 0, 0]);

    let state = Arc::new(Mutex::new(ScriptState {
        cmds: Vec::with_capacity(2048),
        overlay: HashMap::new(),
        est_blocks: 0,
        logs: Vec::new(),
        aborted: None,
    }));

    let mut engine = Engine::new();
    engine.set_max_operations(max_ops);
    engine.set_max_expr_depths(max_expr_depth, max_fn_expr_depth);
    engine.set_max_call_levels(32);
    engine.set_max_string_size(65_536);
    engine.set_max_array_size(65_536);
    engine.set_max_map_size(16_384);

    // Sandbox deterministic step/block-budget guard + optional wall-clock circuit breaker via Rhai `on_progress`
    let started_at = Instant::now();
    let timeout_dur = (timeout_ms > 0).then(|| Duration::from_millis(timeout_ms));
    let check_mask: u64 = if timeout_ms > 0 && timeout_ms <= 250 {
        0x3F
    } else {
        0x3FF
    };
    let ops_counter = Arc::new(AtomicU64::new(0));
    {
        let st_prog = state.clone();
        let ops_c = ops_counter.clone();
        engine.on_progress(move |ops| {
            ops_c.store(ops, Ordering::Relaxed);
            if ops > max_ops {
                return Some(Dynamic::from("RHAI_MAX_OPERATIONS"));
            }
            if (ops & check_mask) == 0 {
                if let Some(lim) = timeout_dur
                    && started_at.elapsed() >= lim
                {
                    return Some(Dynamic::from("RHAI_TIMEOUT"));
                }
                let g = st_prog.lock();
                if g.aborted.is_some() || g.est_blocks > max_blocks {
                    return Some(Dynamic::from("RHAI_BLOCK_BUDGET"));
                }
            }
            None
        });
    }

    // Register programmable architectural geometry & SDF library (symmetry, Bézier, polygon, revolve, loft, SDF)
    super::rhai_arch_fns::register_arch_geometry_fns(&mut engine, state.clone());

    // Voxel write commands
    {
        let st = state.clone();
        engine.register_fn("set", move |x: i64, y: i64, z: i64, blk: &str| {
            let mut g = st.lock();
            if g.est_blocks >= MAX_SCRIPT_EST_BLOCKS {
                g.aborted =
                    Some("Exceeded max 2.5M blocks budget in single eval_sculpt call".into());
                return;
            }
            g.est_blocks += 1;
            let bs = blk.to_string();
            g.overlay.insert((x as i32, y as i32, z as i32), bs.clone());
            g.cmds
                .push(ScriptCmd::Set(x as i32, y as i32, z as i32, bs));
        });
    }
    {
        let st = state.clone();
        engine.register_fn(
            "fill",
            move |x0: i64, y0: i64, z0: i64, x1: i64, y1: i64, z1: i64, blk: &str| {
                let mut g = st.lock();
                let vol = ((x1 - x0).abs() + 1) * ((y1 - y0).abs() + 1) * ((z1 - z0).abs() + 1);
                if g.est_blocks + vol as usize > MAX_SCRIPT_EST_BLOCKS {
                    g.aborted = Some("Exceeded max 4M blocks budget in fill()".into());
                    return;
                }
                g.est_blocks += vol as usize;
                let bs = blk.to_string();
                // Sync modest fills into overlay so `get(x,y,z)` inside the same script sees filled blocks!
                if vol <= 40_000 && g.overlay.len() + (vol as usize) <= 250_000 {
                    let (xa, xb) = ((x0 as i32).min(x1 as i32), (x0 as i32).max(x1 as i32));
                    let (ya, yb) = ((y0 as i32).min(y1 as i32), (y0 as i32).max(y1 as i32));
                    let (za, zb) = ((z0 as i32).min(z1 as i32), (z0 as i32).max(z1 as i32));
                    for x in xa..=xb {
                        for y in ya..=yb {
                            for z in za..=zb {
                                g.overlay.insert((x, y, z), bs.clone());
                            }
                        }
                    }
                }
                g.cmds.push(ScriptCmd::Fill(
                    x0 as i32, y0 as i32, z0 as i32, x1 as i32, y1 as i32, z1 as i32, bs,
                ));
            },
        );
    }
    {
        let st = state.clone();
        engine.register_fn(
            "sphere",
            move |cx: f64, cy: f64, cz: f64, r: f64, blk: &str| {
                let mut g = st.lock();
                let rf = (r as f32).clamp(0.5, 96.0);
                let vol = (4.2 * rf * rf * rf) as usize;
                if g.est_blocks + vol > MAX_SCRIPT_EST_BLOCKS {
                    g.aborted = Some("Exceeded max 2.5M blocks budget in sphere()".into());
                    return;
                }
                g.est_blocks += vol;
                g.cmds.push(ScriptCmd::Sphere(
                    cx as f32,
                    cy as f32,
                    cz as f32,
                    rf,
                    blk.to_string(),
                    false,
                ));
            },
        );
    }
    {
        let st = state.clone();
        engine.register_fn(
            "hollow_sphere",
            move |cx: f64, cy: f64, cz: f64, r: f64, blk: &str| {
                let mut g = st.lock();
                let rf = (r as f32).clamp(0.5, 96.0);
                let vol = (14.0 * rf * rf) as usize;
                if g.est_blocks + vol > MAX_SCRIPT_EST_BLOCKS {
                    g.aborted = Some("Exceeded max 2.5M blocks budget in hollow_sphere()".into());
                    return;
                }
                g.est_blocks += vol;
                g.cmds.push(ScriptCmd::Sphere(
                    cx as f32,
                    cy as f32,
                    cz as f32,
                    rf,
                    blk.to_string(),
                    true,
                ));
            },
        );
    }
    {
        let st = state.clone();
        engine.register_fn(
            "ellipsoid",
            move |cx: f64, cy: f64, cz: f64, rx: f64, ry: f64, rz: f64, blk: &str| {
                let mut g = st.lock();
                let (rxf, ryf, rzf) = (
                    (rx as f32).clamp(0.5, 128.0),
                    (ry as f32).clamp(0.5, 128.0),
                    (rz as f32).clamp(0.5, 128.0),
                );
                let vol = (4.2 * rxf * ryf * rzf) as usize;
                if g.est_blocks + vol > MAX_SCRIPT_EST_BLOCKS {
                    g.aborted = Some("Exceeded max 2.5M blocks budget in ellipsoid()".into());
                    return;
                }
                g.est_blocks += vol;
                g.cmds.push(ScriptCmd::Ellipsoid(
                    cx as f32,
                    cy as f32,
                    cz as f32,
                    rxf,
                    ryf,
                    rzf,
                    blk.to_string(),
                    false,
                ));
            },
        );
    }
    {
        let st = state.clone();
        engine.register_fn(
            "line",
            move |x0: f64, y0: f64, z0: f64, x1: f64, y1: f64, z1: f64, r: f64, blk: &str| {
                let mut g = st.lock();
                let dist = (((x1 - x0).powi(2) + (y1 - y0).powi(2) + (z1 - z0).powi(2)).sqrt()
                    as f32)
                    .max(1.0);
                let rf = (r as f32).clamp(0.0, 24.0);
                let vol = (dist * (rf * 2.0 + 1.0).powi(2)) as usize;
                if g.est_blocks + vol > MAX_SCRIPT_EST_BLOCKS {
                    g.aborted = Some("Exceeded max 2.5M blocks budget in line()".into());
                    return;
                }
                g.est_blocks += vol;
                g.cmds.push(ScriptCmd::Line(
                    x0 as f32,
                    y0 as f32,
                    z0 as f32,
                    x1 as f32,
                    y1 as f32,
                    z1 as f32,
                    rf,
                    blk.to_string(),
                ));
            },
        );
    }
    {
        let st = state.clone();
        engine.register_fn(
            "cylinder",
            move |cx: f64, y0: i64, cz: f64, r: f64, h: i64, blk: &str| {
                let mut g = st.lock();
                let rf = (r as f32).clamp(0.5, 96.0);
                let hi = h.clamp(1, 512) as i32;
                let vol = (std::f32::consts::PI * rf * rf * hi as f32) as usize;
                if g.est_blocks + vol > MAX_SCRIPT_EST_BLOCKS {
                    g.aborted = Some("Exceeded max 4M blocks budget in cylinder()".into());
                    return;
                }
                g.est_blocks += vol;
                g.cmds.push(ScriptCmd::Cylinder(
                    cx as f32,
                    y0 as i32,
                    cz as f32,
                    rf,
                    hi,
                    blk.to_string(),
                    false,
                ));
            },
        );
    }
    {
        let st = state.clone();
        engine.register_fn(
            "hollow_cylinder",
            move |cx: f64, y0: i64, cz: f64, r: f64, h: i64, blk: &str| {
                let mut g = st.lock();
                let rf = (r as f32).clamp(1.0, 96.0);
                let hi = h.clamp(1, 512) as i32;
                let vol = (TAU * rf * hi as f32 * 1.5) as usize;
                if g.est_blocks + vol > MAX_SCRIPT_EST_BLOCKS {
                    g.aborted = Some("Exceeded max 4M blocks budget in hollow_cylinder()".into());
                    return;
                }
                g.est_blocks += vol;
                g.cmds.push(ScriptCmd::Cylinder(
                    cx as f32,
                    y0 as i32,
                    cz as f32,
                    rf,
                    hi,
                    blk.to_string(),
                    true,
                ));
            },
        );
    }
    {
        let st = state.clone();
        engine.register_fn(
            "cone",
            move |cx: f64, y0: i64, cz: f64, r_bot: f64, r_top: f64, h: i64, blk: &str| {
                let mut g = st.lock();
                let rb = (r_bot as f32).clamp(0.5, 96.0);
                let rt = (r_top as f32).clamp(0.0, 96.0);
                let hi = h.clamp(1, 512) as i32;
                let vol = (std::f32::consts::PI * rb.max(rt).powi(2) * hi as f32 * 0.5) as usize;
                if g.est_blocks + vol > MAX_SCRIPT_EST_BLOCKS {
                    g.aborted = Some("Exceeded max 4M blocks budget in cone()".into());
                    return;
                }
                g.est_blocks += vol;
                g.cmds.push(ScriptCmd::Cone(
                    cx as f32,
                    y0 as i32,
                    cz as f32,
                    rb,
                    rt,
                    hi,
                    blk.to_string(),
                    false,
                ));
            },
        );
    }
    {
        let st = state.clone();
        engine.register_fn(
            "hollow_cone",
            move |cx: f64, y0: i64, cz: f64, r_bot: f64, r_top: f64, h: i64, blk: &str| {
                let mut g = st.lock();
                let rb = (r_bot as f32).clamp(0.5, 96.0);
                let rt = (r_top as f32).clamp(0.0, 96.0);
                let hi = h.clamp(1, 512) as i32;
                let vol = (TAU * (rb + rt) * 0.5 * hi as f32 * 1.5) as usize;
                if g.est_blocks + vol > MAX_SCRIPT_EST_BLOCKS {
                    g.aborted = Some("Exceeded max 4M blocks budget in hollow_cone()".into());
                    return;
                }
                g.est_blocks += vol;
                g.cmds.push(ScriptCmd::Cone(
                    cx as f32,
                    y0 as i32,
                    cz as f32,
                    rb,
                    rt,
                    hi,
                    blk.to_string(),
                    true,
                ));
            },
        );
    }
    {
        let st = state.clone();
        engine.register_fn(
            "arch",
            move |x0: f64,
                  y0: f64,
                  z0: f64,
                  x1: f64,
                  y1: f64,
                  z1: f64,
                  peak_h: f64,
                  r: f64,
                  blk: &str| {
                let mut g = st.lock();
                let dist = (((x1 - x0).powi(2) + (y1 - y0).powi(2) + (z1 - z0).powi(2)).sqrt()
                    as f32
                    + (peak_h.abs() as f32) * 1.5)
                    .max(1.0);
                let rf = (r as f32).clamp(0.0, 16.0);
                let vol = (dist * (rf * 2.0 + 1.0).powi(2)) as usize;
                if g.est_blocks + vol > MAX_SCRIPT_EST_BLOCKS {
                    g.aborted = Some("Exceeded max 4M blocks budget in arch()".into());
                    return;
                }
                g.est_blocks += vol;
                g.cmds.push(ScriptCmd::Arch(
                    x0 as f32,
                    y0 as f32,
                    z0 as f32,
                    x1 as f32,
                    y1 as f32,
                    z1 as f32,
                    peak_h as f32,
                    rf,
                    blk.to_string(),
                ));
            },
        );
    }
    {
        let st = state.clone();
        engine.register_fn(
            "ground_down",
            move |x: i64, y: i64, z: i64, blk: &str, max_drop: i64| {
                let mut g = st.lock();
                let drop = max_drop.clamp(1, 256) as i32;
                g.est_blocks += drop as usize;
                g.cmds.push(ScriptCmd::GroundDown(
                    x as i32,
                    y as i32,
                    z as i32,
                    blk.to_string(),
                    drop,
                ));
            },
        );
    }
    {
        let st = state.clone();
        engine.register_fn("set_biome", move |x: i64, z: i64, biome: &str| {
            let mut g = st.lock();
            g.cmds
                .push(ScriptCmd::SetBiome(x as i32, z as i32, biome.to_string()));
        });
    }
    {
        let st = state.clone();
        engine.register_fn("log", move |msg: &str| {
            let mut g = st.lock();
            if g.logs.len() < 64 {
                g.logs.push(msg.to_string());
            }
        });
    }

    // Read-only world queries inside script
    {
        let wa = world_arc.clone();
        let st = state.clone();
        engine.register_fn("get", move |x: i64, y: i64, z: i64| -> String {
            if let Some(s) = st.lock().overlay.get(&(x as i32, y as i32, z as i32)) {
                return s.clone();
            }
            let w = wa.read();
            let id = w.get_id(x as i32, y as i32, z as i32);
            w.palette.vis(id).base_name.clone()
        });
    }
    {
        let wa = world_arc.clone();
        engine.register_fn("surface_y", move |x: i64, z: i64| -> i64 {
            wa.read().surface_y(x as i32, z as i32, None) as i64
        });
    }

    // Fast procedural 2D & 3D noise & math helpers for Rhai:
    // Register full arity & int/float overloads so scripts never hit "Function not found" when
    // calling noise2(x, z), noise2(x, z, seed), noise2(x, z, scale, seed), or fbm2(x, z, octaves/seed)!
    let fbm2_scaled = |x: f32, z: f32, scale: f32, octaves: i64, seed: u32| -> f64 {
        let octs = octaves.clamp(1, 8) as u32;
        let mut amp = 1.0f32;
        let mut amp_sum = 0.0f32;
        let mut sc = scale.abs().max(1e-3);
        let mut acc = 0.0f32;
        for o in 0..octs {
            acc += amp * value_noise2(x, z, sc, seed.wrapping_add(o.wrapping_mul(17)));
            amp_sum += amp;
            amp *= 0.5;
            sc *= 0.5;
        }
        let raw = if amp_sum > 0.0 { acc / amp_sum } else { 0.5 };
        // Smooth contrast expansion so multi-octave value noise uses the full [0.0..1.0] range
        // instead of clustering narrowly around 0.50..0.65!
        (((raw - 0.5) * 1.75) + 0.5).clamp(0.0, 1.0) as f64
    };
    let ridged2_scaled = |x: f32, z: f32, scale: f32, seed: u32| -> f64 {
        let s0 = scale.abs().max(1e-3);
        let n1 = 1.0 - (2.0 * value_noise2(x, z, s0, seed) - 1.0).abs();
        let n2 = 1.0 - (2.0 * value_noise2(x, z, s0 * 0.45, seed.wrapping_add(19)) - 1.0).abs();
        let n3 = 1.0 - (2.0 * value_noise2(x, z, s0 * 0.20, seed.wrapping_add(37)) - 1.0).abs();
        (0.55 * n1 * n1 + 0.30 * n2 * n2 + 0.15 * n3 * n3).clamp(0.0, 1.0) as f64
    };

    // noise2: (f64|i64, f64|i64 [, seed | scale [, seed]]) -> [0.0..1.0]
    engine.register_fn("noise2", |x: f64, z: f64| -> f64 {
        value_noise2(x as f32, z as f32, 1.0, 2026) as f64
    });
    engine.register_fn("noise2", |x: f64, z: f64, seed: i64| -> f64 {
        value_noise2(x as f32, z as f32, 1.0, seed as u32) as f64
    });
    engine.register_fn("noise2", |x: f64, z: f64, scale: f64| -> f64 {
        value_noise2(x as f32, z as f32, scale.abs().max(1e-3) as f32, 2026) as f64
    });
    engine.register_fn("noise2", |x: f64, z: f64, scale: f64, seed: i64| -> f64 {
        value_noise2(
            x as f32,
            z as f32,
            scale.abs().max(1e-3) as f32,
            seed as u32,
        ) as f64
    });
    engine.register_fn("noise2", |x: f64, z: f64, scale: i64, seed: i64| -> f64 {
        value_noise2(
            x as f32,
            z as f32,
            (scale as f32).abs().max(1e-3),
            seed as u32,
        ) as f64
    });
    engine.register_fn("noise2", |x: i64, z: i64| -> f64 {
        value_noise2(x as f32, z as f32, 16.0, 2026) as f64
    });
    engine.register_fn("noise2", |x: i64, z: i64, seed: i64| -> f64 {
        value_noise2(x as f32, z as f32, 16.0, seed as u32) as f64
    });
    engine.register_fn("noise2", |x: i64, z: i64, scale: f64| -> f64 {
        value_noise2(x as f32, z as f32, scale.abs().max(1e-3) as f32, 2026) as f64
    });
    engine.register_fn("noise2", |x: i64, z: i64, scale: f64, seed: i64| -> f64 {
        value_noise2(
            x as f32,
            z as f32,
            scale.abs().max(1e-3) as f32,
            seed as u32,
        ) as f64
    });
    engine.register_fn("noise2", |x: i64, z: i64, scale: i64, seed: i64| -> f64 {
        value_noise2(
            x as f32,
            z as f32,
            (scale as f32).abs().max(1e-3),
            seed as u32,
        ) as f64
    });

    // noise3: (x, y, z [, seed | scale [, seed]]) -> [0.0..1.0]
    engine.register_fn("noise3", |x: f64, y: f64, z: f64| -> f64 {
        value_noise3(x as f32, y as f32, z as f32, 1.0, 2026) as f64
    });
    engine.register_fn("noise3", |x: f64, y: f64, z: f64, seed: i64| -> f64 {
        value_noise3(x as f32, y as f32, z as f32, 1.0, seed as u32) as f64
    });
    engine.register_fn(
        "noise3",
        |x: f64, y: f64, z: f64, scale: f64, seed: i64| -> f64 {
            value_noise3(
                x as f32,
                y as f32,
                z as f32,
                scale.abs().max(1e-3) as f32,
                seed as u32,
            ) as f64
        },
    );
    engine.register_fn("noise3", |x: i64, y: i64, z: i64| -> f64 {
        value_noise3(x as f32, y as f32, z as f32, 16.0, 2026) as f64
    });
    engine.register_fn("noise3", |x: i64, y: i64, z: i64, seed: i64| -> f64 {
        value_noise3(x as f32, y as f32, z as f32, 16.0, seed as u32) as f64
    });
    engine.register_fn(
        "noise3",
        |x: i64, y: i64, z: i64, scale: f64, seed: i64| -> f64 {
            value_noise3(
                x as f32,
                y as f32,
                z as f32,
                scale.abs().max(1e-3) as f32,
                seed as u32,
            ) as f64
        },
    );

    // fbm2: full-contrast multi-octave noise in [0.0..1.0].
    // Default wavelength is 32 blocks (rich hills & valleys across a 200x200 area), with explicit
    // `(x, z, scale, octaves [, seed])` overloads supporting both int and float coordinates!
    engine.register_fn("fbm2", move |x: f64, z: f64| -> f64 {
        fbm2_scaled(x as f32, z as f32, 32.0, 4, 2026)
    });
    engine.register_fn("fbm2", move |x: f64, z: f64, seed: i64| -> f64 {
        fbm2_scaled(x as f32, z as f32, 32.0, 4, seed as u32)
    });
    engine.register_fn(
        "fbm2",
        move |x: f64, z: f64, scale: f64, octaves: i64| -> f64 {
            fbm2_scaled(x as f32, z as f32, scale as f32, octaves, 2026)
        },
    );
    engine.register_fn(
        "fbm2",
        move |x: f64, z: f64, scale: f64, octaves: i64, seed: i64| -> f64 {
            fbm2_scaled(x as f32, z as f32, scale as f32, octaves, seed as u32)
        },
    );
    engine.register_fn("fbm2", move |x: i64, z: i64| -> f64 {
        fbm2_scaled(x as f32, z as f32, 32.0, 4, 2026)
    });
    engine.register_fn("fbm2", move |x: i64, z: i64, seed: i64| -> f64 {
        fbm2_scaled(x as f32, z as f32, 32.0, 4, seed as u32)
    });
    engine.register_fn(
        "fbm2",
        move |x: i64, z: i64, scale: f64, octaves: i64| -> f64 {
            fbm2_scaled(x as f32, z as f32, scale as f32, octaves, 2026)
        },
    );
    engine.register_fn(
        "fbm2",
        move |x: i64, z: i64, scale: f64, octaves: i64, seed: i64| -> f64 {
            fbm2_scaled(x as f32, z as f32, scale as f32, octaves, seed as u32)
        },
    );
    engine.register_fn(
        "fbm2",
        move |x: i64, z: i64, scale: i64, octaves: i64, seed: i64| -> f64 {
            fbm2_scaled(x as f32, z as f32, scale as f32, octaves, seed as u32)
        },
    );
    let _ = fbm2;

    engine.register_fn("fbm3", |x: f64, y: f64, z: f64| -> f64 {
        fbm3(x as f32, y as f32, z as f32, 2026) as f64
    });
    engine.register_fn("fbm3", |x: f64, y: f64, z: f64, seed: i64| -> f64 {
        fbm3(x as f32, y as f32, z as f32, seed as u32) as f64
    });
    engine.register_fn("fbm3", |x: i64, y: i64, z: i64, seed: i64| -> f64 {
        fbm3(x as f32, y as f32, z as f32, seed as u32) as f64
    });
    engine.register_fn("ridged2", move |x: f64, z: f64| -> f64 {
        ridged2_scaled(x as f32, z as f32, 36.0, 2026)
    });
    engine.register_fn("ridged2", move |x: f64, z: f64, seed: i64| -> f64 {
        ridged2_scaled(x as f32, z as f32, 36.0, seed as u32)
    });
    engine.register_fn(
        "ridged2",
        move |x: f64, z: f64, scale: f64, seed: i64| -> f64 {
            ridged2_scaled(x as f32, z as f32, scale as f32, seed as u32)
        },
    );
    engine.register_fn("ridged2", move |x: i64, z: i64| -> f64 {
        ridged2_scaled(x as f32, z as f32, 36.0, 2026)
    });
    engine.register_fn("ridged2", move |x: i64, z: i64, seed: i64| -> f64 {
        ridged2_scaled(x as f32, z as f32, 36.0, seed as u32)
    });
    let _ = ridged2;
    engine.register_fn("hash2", |x: i64, z: i64| -> f64 {
        hash2(x as i32, z as i32, 2026) as f64
    });
    engine.register_fn("hash2", |x: i64, z: i64, seed: i64| -> f64 {
        hash2(x as i32, z as i32, seed as u32) as f64
    });
    engine.register_fn("atan2", |y: f64, x: f64| -> f64 { y.atan2(x) });
    engine.register_fn("hypot", |x: f64, y: f64| -> f64 { x.hypot(y) });
    engine.register_fn("hypot3", |x: f64, y: f64, z: f64| -> f64 {
        (x * x + y * y + z * z).sqrt()
    });
    engine.register_fn("smoothstep", |e0: f64, e1: f64, x: f64| -> f64 {
        smoothstep(e0 as f32, e1 as f32, x as f32) as f64
    });
    engine.register_fn("clamp", |x: f64, lo: f64, hi: f64| -> f64 {
        x.clamp(lo, hi)
    });
    engine.register_fn("lerp", |a: f64, b: f64, t: f64| -> f64 { a + (b - a) * t });
    engine.register_fn("to_int", |x: f64| -> i64 { x.round() as i64 });
    engine.register_fn("to_float", |x: i64| -> f64 { x as f64 });

    let mut scope = Scope::new();
    scope.push_constant("PI", std::f64::consts::PI);
    scope.push_constant("TAU", std::f64::consts::TAU);
    scope.push_constant("SUBVOXEL_SCALE", subvoxel_scale as i64);
    scope.push_constant("ORIGIN_X", sv_origin[0] as i64);
    scope.push_constant("ORIGIN_Y", sv_origin[1] as i64);
    scope.push_constant("ORIGIN_Z", sv_origin[2] as i64);
    if let Some(params) = args.get("params").and_then(|v| v.as_object()) {
        for (k, v) in params {
            if let Some(i) = v.as_i64() {
                scope.push(k.clone(), i);
            } else if let Some(f) = v.as_f64() {
                scope.push(k.clone(), f);
            } else if let Some(s) = v.as_str() {
                scope.push(k.clone(), s.to_string());
            } else if let Some(b) = v.as_bool() {
                scope.push(k.clone(), b);
            }
        }
    }

    let eval_res = engine
        .eval_with_scope::<Dynamic>(&mut scope, code)
        .map_err(|err| {
            let pos = err.position();
            let line = pos.line();
            let col = pos.position();
            let elapsed_ms = started_at.elapsed().as_millis() as u64;
            let (code_tag, detail) = match err.as_ref() {
                EvalAltResult::ErrorTooManyOperations(_) => (
                    "RHAI_MAX_OPERATIONS",
                    format!("Script exceeded max_operations limit ({} ops)", max_ops),
                ),
                EvalAltResult::ErrorTerminated(val, _) => {
                    let reason = val.to_string();
                    match reason.as_str() {
                        "RHAI_TIMEOUT" => (
                            "RHAI_TIMEOUT",
                            format!(
                                "Script timed out after {}ms (limit {}ms)",
                                elapsed_ms, timeout_ms
                            ),
                        ),
                        "RHAI_MAX_OPERATIONS" => (
                            "RHAI_MAX_OPERATIONS",
                            format!("Script exceeded max_operations limit ({} ops)", max_ops),
                        ),
                        "RHAI_BLOCK_BUDGET" => {
                            (
                                "RHAI_BLOCK_BUDGET",
                                state.lock().aborted.clone().unwrap_or_else(|| {
                                    "Exceeded max voxel write budget".to_string()
                                }),
                            )
                        }
                        _ => ("RHAI_TERMINATED", format!("Script terminated: {}", reason)),
                    }
                }
                EvalAltResult::ErrorParsing(pe, _) => {
                    let pe_s = pe.to_string();
                    if pe_s.to_lowercase().contains("depth") || pe_s.to_lowercase().contains("deep")
                    {
                        (
                            "RHAI_EXPR_DEPTH_LIMIT",
                            format!("Expression depth limit exceeded: {}", pe_s),
                        )
                    } else {
                        ("RHAI_SYNTAX_ERROR", format!("Syntax error: {}", pe_s))
                    }
                }
                EvalAltResult::ErrorStackOverflow(_) => (
                    "RHAI_STACK_OVERFLOW",
                    "Script call stack overflow (exceeded max call depth)".to_string(),
                ),
                _ => ("RHAI_RUNTIME_ERROR", err.to_string()),
            };
            let ops_used = ops_counter.load(Ordering::Relaxed);
            let is_timeout = code_tag == "RHAI_TIMEOUT";
            serde_json::to_string(&json!({
                "error": true,
                "status": if is_timeout { "TIMEOUT" } else { "FAIL" },
                "is_timeout": is_timeout,
                "code": code_tag,
                "line": line,
                "column": col,
                "message": detail,
                "budget_mode": budget_mode,
                "max_operations": max_ops,
                "operations_executed": ops_used,
                "max_blocks": max_blocks,
                "timeout_ms": timeout_ms,
                "elapsed_ms": elapsed_ms
            }))
            .unwrap_or_else(|_| {
                format!(
                    "Rhai sculpt error [{}] at line {:?}: {}",
                    code_tag, line, detail
                )
            })
        })?;

    let (cmds, logs, est, aborted) = {
        let mut g = state.lock();
        (
            std::mem::take(&mut g.cmds),
            std::mem::take(&mut g.logs),
            g.est_blocks,
            g.aborted.take(),
        )
    };
    if let Some(err) = aborted {
        return Err(err);
    }

    // Check region lock bounds & commit atomically inside ONE Undo transaction!
    let mut w = world_arc.write();
    if let Some(agent) = caller_agent
        && !agent.is_empty()
        && !w.region_locks.is_empty()
    {
        // Compute XZ span of script commands
        let mut min_x = i32::MAX;
        let mut max_x = i32::MIN;
        let mut min_z = i32::MAX;
        let mut max_z = i32::MIN;
        for c in &cmds {
            match *c {
                ScriptCmd::Set(x, _, z, _)
                | ScriptCmd::GroundDown(x, _, z, _, _)
                | ScriptCmd::SetBiome(x, z, _) => {
                    min_x = min_x.min(x);
                    max_x = max_x.max(x);
                    min_z = min_z.min(z);
                    max_z = max_z.max(z);
                }
                ScriptCmd::Fill(x0, _, z0, x1, _, z1, _) => {
                    min_x = min_x.min(x0.min(x1));
                    max_x = max_x.max(x0.max(x1));
                    min_z = min_z.min(z0.min(z1));
                    max_z = max_z.max(z0.max(z1));
                }
                ScriptCmd::Sphere(cx, _, cz, r, _, _) => {
                    let ri = r.ceil() as i32;
                    min_x = min_x.min(cx as i32 - ri);
                    max_x = max_x.max(cx as i32 + ri);
                    min_z = min_z.min(cz as i32 - ri);
                    max_z = max_z.max(cz as i32 + ri);
                }
                ScriptCmd::Ellipsoid(cx, _, cz, rx, _, rz, _, _) => {
                    min_x = min_x.min(cx as i32 - rx.ceil() as i32);
                    max_x = max_x.max(cx as i32 + rx.ceil() as i32);
                    min_z = min_z.min(cz as i32 - rz.ceil() as i32);
                    max_z = max_z.max(cz as i32 + rz.ceil() as i32);
                }
                ScriptCmd::Line(x0, _, z0, x1, _, z1, r, _)
                | ScriptCmd::Arch(x0, _, z0, x1, _, z1, _, r, _) => {
                    let ri = r.ceil() as i32;
                    min_x = min_x.min(x0.min(x1) as i32 - ri);
                    max_x = max_x.max(x0.max(x1) as i32 + ri);
                    min_z = min_z.min(z0.min(z1) as i32 - ri);
                    max_z = max_z.max(z0.max(z1) as i32 + ri);
                }
                ScriptCmd::Cylinder(cx, _, cz, r, _, _, _) => {
                    let ri = r.ceil() as i32;
                    min_x = min_x.min(cx as i32 - ri);
                    max_x = max_x.max(cx as i32 + ri);
                    min_z = min_z.min(cz as i32 - ri);
                    max_z = max_z.max(cz as i32 + ri);
                }
                ScriptCmd::Cone(cx, _, cz, rb, rt, _, _, _) => {
                    let ri = rb.max(rt).ceil() as i32;
                    min_x = min_x.min(cx as i32 - ri);
                    max_x = max_x.max(cx as i32 + ri);
                    min_z = min_z.min(cz as i32 - ri);
                    max_z = max_z.max(cz as i32 + ri);
                }
            }
        }
        if min_x <= max_x {
            let (wmin_x, wmax_x, wmin_z, wmax_z) = if subvoxel_scale > 1 {
                (
                    sv_origin[0] + min_x.div_euclid(subvoxel_scale),
                    sv_origin[0] + max_x.div_euclid(subvoxel_scale),
                    sv_origin[2] + min_z.div_euclid(subvoxel_scale),
                    sv_origin[2] + max_z.div_euclid(subvoxel_scale),
                )
            } else {
                (min_x, max_x, min_z, max_z)
            };
            if let Some(conflict) =
                w.check_region_conflict(Some(agent), wmin_x, wmax_x, wmin_z, wmax_z)
            {
                return Err(conflict);
            }
        }
    }

    let cmd_count = cmds.len();
    if subvoxel_scale > 1 {
        let opts = crate::subvoxel::CompileOptions::from_args(args);
        let mut grid = crate::subvoxel::SubVoxelGrid::new(subvoxel_scale, sv_origin);
        let hyd = if opts.merge_existing { Some(&*w) } else { None };
        for cmd in cmds {
            match cmd {
                ScriptCmd::Set(x, y, z, s) => {
                    grid.set_sub(hyd, x, y, z, &s);
                }
                ScriptCmd::Fill(x0, y0, z0, x1, y1, z1, s) => {
                    for x in x0.min(x1)..=x0.max(x1) {
                        for y in y0.min(y1)..=y0.max(y1) {
                            for z in z0.min(z1)..=z0.max(z1) {
                                grid.set_sub(hyd, x, y, z, &s);
                            }
                        }
                    }
                }
                ScriptCmd::Sphere(cx, cy, cz, r, s, hollow) => {
                    let ri = r.ceil() as i32;
                    let r2 = r * r;
                    let ir2 = (r - 1.25).max(0.0).powi(2);
                    for dx in -ri..=ri {
                        for dy in -ri..=ri {
                            for dz in -ri..=ri {
                                let d2 = (dx * dx + dy * dy + dz * dz) as f32;
                                if d2 <= r2 && (!hollow || d2 >= ir2) {
                                    grid.set_sub(
                                        hyd,
                                        cx.round() as i32 + dx,
                                        cy.round() as i32 + dy,
                                        cz.round() as i32 + dz,
                                        &s,
                                    );
                                }
                            }
                        }
                    }
                }
                ScriptCmd::Ellipsoid(cx, cy, cz, rx, ry, rz, s, hollow) => {
                    let (rxi, ryi, rzi) = (rx.ceil() as i32, ry.ceil() as i32, rz.ceil() as i32);
                    for dx in -rxi..=rxi {
                        for dy in -ryi..=ryi {
                            for dz in -rzi..=rzi {
                                let v = (dx as f32 / rx).powi(2)
                                    + (dy as f32 / ry).powi(2)
                                    + (dz as f32 / rz).powi(2);
                                if v <= 1.0 && (!hollow || v >= 0.72) {
                                    grid.set_sub(
                                        hyd,
                                        cx.round() as i32 + dx,
                                        cy.round() as i32 + dy,
                                        cz.round() as i32 + dz,
                                        &s,
                                    );
                                }
                            }
                        }
                    }
                }
                ScriptCmd::Line(x0, y0, z0, x1, y1, z1, r, s) => {
                    let dx = x1 - x0;
                    let dy = y1 - y0;
                    let dz = z1 - z0;
                    let steps = (dx.abs().max(dy.abs()).max(dz.abs()) * 2.0).ceil().max(1.0) as i32;
                    let ri = r.ceil() as i32;
                    let r2 = r * r + 0.15;
                    for i in 0..=steps {
                        let t = i as f32 / steps as f32;
                        let px = (x0 + dx * t).round() as i32;
                        let py = (y0 + dy * t).round() as i32;
                        let pz = (z0 + dz * t).round() as i32;
                        if ri <= 0 {
                            grid.set_sub(hyd, px, py, pz, &s);
                        } else {
                            for ox in -ri..=ri {
                                for oy in -ri..=ri {
                                    for oz in -ri..=ri {
                                        if (ox * ox + oy * oy + oz * oz) as f32 <= r2 {
                                            grid.set_sub(hyd, px + ox, py + oy, pz + oz, &s);
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                ScriptCmd::Cylinder(cx, y0, cz, r, h, s, hollow) => {
                    let ri = r.ceil() as i32;
                    let r2 = r * r + 0.2;
                    let ir2 = (r - 1.25).max(0.0).powi(2);
                    for dy in 0..h {
                        let sy = y0 + dy;
                        for dx in -ri..=ri {
                            for dz in -ri..=ri {
                                let d2 = (dx * dx + dz * dz) as f32;
                                if d2 <= r2 && (!hollow || d2 >= ir2) {
                                    grid.set_sub(
                                        hyd,
                                        cx.round() as i32 + dx,
                                        sy,
                                        cz.round() as i32 + dz,
                                        &s,
                                    );
                                }
                            }
                        }
                    }
                }
                ScriptCmd::Cone(cx, y0, cz, r_bot, r_top, h, s, hollow) => {
                    let hm = (h - 1).max(1) as f32;
                    for dy in 0..h {
                        let t = dy as f32 / hm;
                        let r = r_bot + (r_top - r_bot) * t;
                        let ri = r.ceil() as i32;
                        let r2 = r * r + 0.25;
                        let ir2 = (r - 1.25).max(0.0).powi(2);
                        let sy = y0 + dy;
                        for dx in -ri..=ri {
                            for dz in -ri..=ri {
                                let d2 = (dx * dx + dz * dz) as f32;
                                if d2 <= r2 && (!hollow || d2 >= ir2 || r <= 1.3) {
                                    grid.set_sub(
                                        hyd,
                                        cx.round() as i32 + dx,
                                        sy,
                                        cz.round() as i32 + dz,
                                        &s,
                                    );
                                }
                            }
                        }
                    }
                }
                ScriptCmd::Arch(x0, y0, z0, x1, y1, z1, peak_h, r, s) => {
                    let span = ((x1 - x0).powi(2) + (y1 - y0).powi(2) + (z1 - z0).powi(2)).sqrt();
                    let steps = ((span + peak_h.abs() * 2.0) * 2.5).ceil().max(8.0) as i32;
                    let ri = r.ceil() as i32;
                    let r2 = r * r + 0.15;
                    for i in 0..=steps {
                        let t = i as f32 / steps as f32;
                        let lift = 4.0 * t * (1.0 - t) * peak_h;
                        let px = (x0 + (x1 - x0) * t).round() as i32;
                        let py = (y0 + (y1 - y0) * t + lift).round() as i32;
                        let pz = (z0 + (z1 - z0) * t).round() as i32;
                        if ri <= 0 {
                            grid.set_sub(hyd, px, py, pz, &s);
                        } else {
                            for ox in -ri..=ri {
                                for oy in -ri..=ri {
                                    for oz in -ri..=ri {
                                        if (ox * ox + oy * oy + oz * oz) as f32 <= r2 {
                                            grid.set_sub(hyd, px + ox, py + oy, pz + oz, &s);
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                ScriptCmd::GroundDown(x, y, z, s, drop) => {
                    for dy in 1..=drop {
                        grid.set_sub(hyd, x, y - dy, z, &s);
                    }
                }
                ScriptCmd::SetBiome(_, _, _) => {}
            }
        }
        let part_id_req = args
            .get("part_id")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string());
        if let Some(ref pid) = part_id_req
            && args
                .get("replace_part")
                .and_then(|v| v.as_bool())
                .unwrap_or(false)
        {
            let _ = w.reset_named_part(pid);
        }
        let (stats, dirty) = grid.compile_into_world(
            &mut w,
            &format!("eval_sculpt_{}x({})", subvoxel_scale, label),
            &opts,
        );
        let bounds = w.last_tx_bounds;
        if let Some(ref pid) = part_id_req {
            let _ = w.record_part_from_last_tx(pid, "eval_sculpt", &label);
        }
        let dirty_chunks = dirty.len();
        let blocks_written = stats.compiled_blocks + stats.cleared_air;
        let ops_used = ops_counter.load(Ordering::Relaxed);
        let elapsed_ms = started_at.elapsed().as_millis() as u64;
        return Ok((
            EvalSculptReport {
                ok: true,
                label,
                part_id: part_id_req,
                bounds,
                commands_executed: cmd_count,
                blocks_written,
                dirty_chunks,
                resolved_blocks: None,
                budget_mode,
                max_operations: max_ops,
                operations_executed: ops_used,
                max_blocks,
                timeout_ms,
                elapsed_ms,
                logs,
                result_value: eval_res.to_string(),
                subvoxel_stats: Some(stats),
            },
            dirty,
        ));
    }

    let part_id_req = args
        .get("part_id")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string());
    let mut pre_dirty: HashSet<(i32, i32)> = HashSet::new();
    if let Some(ref pid) = part_id_req
        && args
            .get("replace_part")
            .and_then(|v| v.as_bool())
            .unwrap_or(false)
        && let Ok((_rec, _rev, reset_dirty)) = w.reset_named_part(pid)
    {
        pre_dirty.extend(reset_dirty);
    }

    let mut blocks_written = 0usize;
    w.begin_tx(&format!("eval_sculpt({})", label), est > 60_000);
    for cmd in cmds {
        match cmd {
            ScriptCmd::Set(x, y, z, s) => {
                let id = w.palette.get_or_insert(&s);
                w.set_id(x, y, z, id);
                blocks_written += 1;
            }
            ScriptCmd::Fill(x0, y0, z0, x1, y1, z1, s) => {
                let id = w.palette.get_or_insert(&s);
                for x in x0.min(x1)..=x0.max(x1) {
                    for y in y0.min(y1)..=y0.max(y1) {
                        for z in z0.min(z1)..=z0.max(z1) {
                            w.set_id(x, y, z, id);
                            blocks_written += 1;
                        }
                    }
                }
            }
            ScriptCmd::Sphere(cx, cy, cz, r, s, hollow) => {
                let id = w.palette.get_or_insert(&s);
                let ri = r.ceil() as i32;
                let r2 = r * r;
                let ir2 = (r - 1.25).max(0.0).powi(2);
                for dx in -ri..=ri {
                    for dy in -ri..=ri {
                        for dz in -ri..=ri {
                            let d2 = (dx * dx + dy * dy + dz * dz) as f32;
                            if d2 <= r2 && (!hollow || d2 >= ir2) {
                                w.set_id(
                                    cx.round() as i32 + dx,
                                    cy.round() as i32 + dy,
                                    cz.round() as i32 + dz,
                                    id,
                                );
                                blocks_written += 1;
                            }
                        }
                    }
                }
            }
            ScriptCmd::Ellipsoid(cx, cy, cz, rx, ry, rz, s, hollow) => {
                let id = w.palette.get_or_insert(&s);
                let (rxi, ryi, rzi) = (rx.ceil() as i32, ry.ceil() as i32, rz.ceil() as i32);
                for dx in -rxi..=rxi {
                    for dy in -ryi..=ryi {
                        for dz in -rzi..=rzi {
                            let v = (dx as f32 / rx).powi(2)
                                + (dy as f32 / ry).powi(2)
                                + (dz as f32 / rz).powi(2);
                            if v <= 1.0 && (!hollow || v >= 0.72) {
                                w.set_id(
                                    cx.round() as i32 + dx,
                                    cy.round() as i32 + dy,
                                    cz.round() as i32 + dz,
                                    id,
                                );
                                blocks_written += 1;
                            }
                        }
                    }
                }
            }
            ScriptCmd::Line(x0, y0, z0, x1, y1, z1, r, s) => {
                let id = w.palette.get_or_insert(&s);
                let dx = x1 - x0;
                let dy = y1 - y0;
                let dz = z1 - z0;
                let steps = (dx.abs().max(dy.abs()).max(dz.abs()) * 2.0).ceil().max(1.0) as i32;
                let ri = r.ceil() as i32;
                let r2 = r * r + 0.15;
                for i in 0..=steps {
                    let t = i as f32 / steps as f32;
                    let px = (x0 + dx * t).round() as i32;
                    let py = (y0 + dy * t).round() as i32;
                    let pz = (z0 + dz * t).round() as i32;
                    if ri <= 0 {
                        w.set_id(px, py, pz, id);
                        blocks_written += 1;
                    } else {
                        for ox in -ri..=ri {
                            for oy in -ri..=ri {
                                for oz in -ri..=ri {
                                    if (ox * ox + oy * oy + oz * oz) as f32 <= r2 {
                                        w.set_id(px + ox, py + oy, pz + oz, id);
                                        blocks_written += 1;
                                    }
                                }
                            }
                        }
                    }
                }
            }
            ScriptCmd::Cylinder(cx, y0, cz, r, h, s, hollow) => {
                let id = w.palette.get_or_insert(&s);
                let ri = r.ceil() as i32;
                let r2 = r * r + 0.2;
                let ir2 = (r - 1.25).max(0.0).powi(2);
                for dy in 0..h {
                    let wy = y0 + dy;
                    for dx in -ri..=ri {
                        for dz in -ri..=ri {
                            let d2 = (dx * dx + dz * dz) as f32;
                            if d2 <= r2 && (!hollow || d2 >= ir2) {
                                w.set_id(cx.round() as i32 + dx, wy, cz.round() as i32 + dz, id);
                                blocks_written += 1;
                            }
                        }
                    }
                }
            }
            ScriptCmd::Cone(cx, y0, cz, r_bot, r_top, h, s, hollow) => {
                let id = w.palette.get_or_insert(&s);
                let hm = (h - 1).max(1) as f32;
                for dy in 0..h {
                    let t = dy as f32 / hm;
                    let r = r_bot + (r_top - r_bot) * t;
                    let ri = r.ceil() as i32;
                    let r2 = r * r + 0.25;
                    let ir2 = (r - 1.25).max(0.0).powi(2);
                    let wy = y0 + dy;
                    for dx in -ri..=ri {
                        for dz in -ri..=ri {
                            let d2 = (dx * dx + dz * dz) as f32;
                            if d2 <= r2 && (!hollow || d2 >= ir2 || r <= 1.3) {
                                w.set_id(cx.round() as i32 + dx, wy, cz.round() as i32 + dz, id);
                                blocks_written += 1;
                            }
                        }
                    }
                }
            }
            ScriptCmd::Arch(x0, y0, z0, x1, y1, z1, peak_h, r, s) => {
                let id = w.palette.get_or_insert(&s);
                let span = ((x1 - x0).powi(2) + (y1 - y0).powi(2) + (z1 - z0).powi(2)).sqrt();
                let steps = ((span + peak_h.abs() * 2.0) * 2.5).ceil().max(8.0) as i32;
                let ri = r.ceil() as i32;
                let r2 = r * r + 0.15;
                for i in 0..=steps {
                    let t = i as f32 / steps as f32;
                    // Smooth parabolic/Gothic arch rise: 4 * t * (1 - t) * peak_h
                    let lift = 4.0 * t * (1.0 - t) * peak_h;
                    let px = (x0 + (x1 - x0) * t).round() as i32;
                    let py = (y0 + (y1 - y0) * t + lift).round() as i32;
                    let pz = (z0 + (z1 - z0) * t).round() as i32;
                    if ri <= 0 {
                        w.set_id(px, py, pz, id);
                        blocks_written += 1;
                    } else {
                        for ox in -ri..=ri {
                            for oy in -ri..=ri {
                                for oz in -ri..=ri {
                                    if (ox * ox + oy * oy + oz * oz) as f32 <= r2 {
                                        w.set_id(px + ox, py + oy, pz + oz, id);
                                        blocks_written += 1;
                                    }
                                }
                            }
                        }
                    }
                }
            }
            ScriptCmd::GroundDown(x, y, z, s, drop) => {
                let id = w.palette.get_or_insert(&s);
                w.ground_down(x, y, z, id, drop);
                blocks_written += drop as usize;
            }
            ScriptCmd::SetBiome(x, z, b) => {
                let bid = w.get_or_insert_biome(&b);
                w.set_biome(x, z, bid);
            }
        }
    }
    let mut dirty = w.commit_tx();
    dirty.extend(pre_dirty);
    let bounds = w.last_tx_bounds;
    if let Some(ref pid) = part_id_req {
        let _ = w.record_part_from_last_tx(pid, "eval_sculpt", &label);
    }
    let resolved_blocks = if args
        .get("auto_resolve")
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
        && let Some(bb) = bounds
    {
        let (rep, res_dirty) = crate::resolve::resolve_world_v1010(
            &mut w,
            &crate::resolve::ResolveOpts {
                bounds: Some(bb),
                auto_stairs: true,
                auto_waterlog: true,
                auto_leaves: true,
                auto_seal_roof: false,
                auto_seal_seams: false,
                seal_block: "stone_bricks",
            },
        );
        dirty.extend(res_dirty);
        Some(
            rep.stairs_joined
                + rep.walls_connected
                + rep.mod_blocks_connected
                + rep.leaves_persisted,
        )
    } else {
        None
    };
    let dirty_chunks = dirty.len();
    let ops_used = ops_counter.load(Ordering::Relaxed);
    let elapsed_ms = started_at.elapsed().as_millis() as u64;

    Ok((
        EvalSculptReport {
            ok: true,
            label,
            part_id: part_id_req,
            bounds,
            commands_executed: cmd_count,
            blocks_written,
            dirty_chunks,
            resolved_blocks,
            budget_mode,
            max_operations: max_ops,
            operations_executed: ops_used,
            max_blocks,
            timeout_ms,
            elapsed_ms,
            logs,
            result_value: eval_res.to_string(),
            subvoxel_stats: None,
        },
        dirty,
    ))
}

/// --------------------------------------------------------------------------
/// P3.3: Multi-Agent Same-World Region Locking Helpers!
/// --------------------------------------------------------------------------
pub fn claim_region(world: &mut World, args: &Value, now_ts: u64) -> Result<RegionLock, String> {
    let agent_id = j_str(args, "agent_id", "agent-1").trim().to_string();
    if agent_id.is_empty() {
        return Err("agent_id cannot be empty".into());
    }
    let label = j_str(args, "label", &agent_id).to_string();
    let x0 = j_i32(args, "min_x", j_i32(args, "x0", -64));
    let x1 = j_i32(args, "max_x", j_i32(args, "x1", 64));
    let z0 = j_i32(args, "min_z", j_i32(args, "z0", -64));
    let z1 = j_i32(args, "max_z", j_i32(args, "z1", 64));
    let (min_x, max_x) = (x0.min(x1), x0.max(x1));
    let (min_z, max_z) = (z0.min(z1), z0.max(z1));

    if let Some(conflict) = world.check_region_conflict(Some(&agent_id), min_x, max_x, min_z, max_z)
    {
        return Err(conflict);
    }

    let colors = [
        "#38bdf8", "#a78bfa", "#34d399", "#fbbf24", "#f472b6", "#fb7185",
    ];
    let color = args
        .get("color")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .unwrap_or_else(|| colors[world.region_locks.len() % colors.len()].to_string());
    let id = j_str(args, "region_id", "").trim().to_string();
    let id = if id.is_empty() {
        format!("{}-{}", agent_id, world.region_locks.len() + 1)
    } else {
        id
    };

    let lock = RegionLock {
        id: id.clone(),
        agent_id,
        label,
        color,
        min_x,
        max_x,
        min_z,
        max_z,
        created_at: now_ts,
    };
    world.region_locks.insert(id, lock.clone());
    Ok(lock)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn test_world_arc() -> Arc<crate::lock_order::WorldRwLock<World>> {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        Arc::new(crate::lock_order::WorldRwLock::new(World::new(&assets)))
    }

    #[test]
    fn test_rhai_sandbox_max_operations_and_timeout_return_structured_line_error() {
        let w = test_world_arc();

        // 1. Infinite loop must trigger RHAI_MAX_OPERATIONS with exact line number!
        let err_ops = op_eval_sculpt(
            &w,
            &json!({
                "code": "let x = 0;\nwhile true {\n    x += 1;\n}",
                "max_operations": 5000,
                "timeout_ms": 5000
            }),
            None,
        )
        .unwrap_err();
        let parsed_ops: Value = serde_json::from_str(&err_ops).expect("structured JSON error");
        assert_eq!(parsed_ops["code"], "RHAI_MAX_OPERATIONS");
        assert!(
            parsed_ops["line"].as_u64().unwrap_or(0) >= 2,
            "Expected line >= 2: {}",
            parsed_ops
        );

        // 2. Long busy loop with tight wall-clock timeout_ms must trigger RHAI_TIMEOUT gracefully!
        let err_to = op_eval_sculpt(
            &w,
            &json!({
                "code": "let s = 0.0;\nfor i in 0..2000000 {\n    s += fbm3(i * 0.01, 1.0, 2.0, 7);\n}",
                "max_operations": 15_000_000,
                "timeout_ms": 30
            }),
            None,
        )
        .unwrap_err();
        let parsed_to: Value =
            serde_json::from_str(&err_to).expect("structured timeout JSON error");
        assert_eq!(
            parsed_to["code"], "RHAI_TIMEOUT",
            "Expected RHAI_TIMEOUT: {}",
            parsed_to
        );
        assert_eq!(parsed_to["status"], "TIMEOUT");
        assert_eq!(parsed_to["is_timeout"], true);
        assert_eq!(parsed_to["timeout_ms"], 30);
        assert!(
            parsed_to["line"].as_u64().unwrap_or(0) >= 2,
            "Expected line >= 2: {}",
            parsed_to
        );

        // 2b. Deterministic mode (`deterministic: true` -> `timeout_ms == 0`) relies strictly on op/block budgets!
        let (det_rep, _det_dirty) = op_eval_sculpt(
            &w,
            &json!({
                "code": "let s = 0; for i in 0..50 { s += i; } s",
                "deterministic": true,
                "max_operations": 10_000
            }),
            None,
        )
        .expect("deterministic ops-only script must succeed");
        assert_eq!(det_rep.budget_mode, "deterministic_ops_only");
        assert_eq!(det_rep.timeout_ms, 0);
        assert!(det_rep.operations_executed > 0 && det_rep.operations_executed <= 10_000);
        // Same deterministic script hitting op budget reports status=FAIL (distinct from TIMEOUT)
        let det_err = op_eval_sculpt(
            &w,
            &json!({
                "code": "let x = 0; while true { x += 1; }",
                "deterministic": true,
                "max_operations": 2000
            }),
            None,
        )
        .unwrap_err();
        let det_parsed: Value = serde_json::from_str(&det_err).unwrap();
        assert_eq!(det_parsed["code"], "RHAI_MAX_OPERATIONS");
        assert_eq!(det_parsed["status"], "FAIL");
        assert_eq!(det_parsed["is_timeout"], false);
        assert_eq!(det_parsed["timeout_ms"], 0);
        assert_eq!(det_parsed["budget_mode"], "deterministic_ops_only");

        // 3. Deeply nested expression must hit depth guard gracefully!
        let deep = format!("{}{}{}", "(".repeat(40), "1 + 2", ")".repeat(40));
        let err_depth = op_eval_sculpt(
            &w,
            &json!({
                "code": deep,
                "max_expr_depth": 12
            }),
            None,
        )
        .unwrap_err();
        let parsed_d: Value =
            serde_json::from_str(&err_depth).expect("structured depth JSON error");
        assert!(
            matches!(
                parsed_d["code"].as_str(),
                Some("RHAI_EXPR_DEPTH_LIMIT") | Some("RHAI_SYNTAX_ERROR")
            ),
            "Unexpected depth error: {}",
            parsed_d
        );
        // Failed sandbox runs must never corrupt world!
        assert_eq!(w.read().info().non_air_blocks, 0);
    }

    #[test]
    fn test_rhai_programmable_arch_geometry_symmetry_bezier_revolve_loft_sdf_and_part_id() {
        let w = test_world_arc();
        let script = r#"
            // 1. Bilateral mirror with stair facing auto-flip (east -> west)
            mirror_x(0, 4, 65, 0, "spruce_stairs[facing=east,half=bottom]");
            // 2. 4-way radial symmetry with 90-degree facing rotation
            radial_set(0, 0, 4, 3, 65, 0, "oak_stairs[facing=north,half=bottom]");
            // 3. Linear bay repetition
            repeat_linear(-4, 64, 8, 2, 0, 0, 5, "stone_bricks");
            // 4. 3D cubic Bezier arch rib & swept tube
            bezier3([-6, 64, -6], [-4, 72, -6], [4, 72, -6], [6, 64, -6], 24, "deepslate_bricks");
            bezier_tube([-3, 64, 10], [-1, 68, 10], [1, 68, 10], [3, 64, 10], 1.0, 12, "spruce_log");
            // 5. Polygonal L-shaped floor fill
            polygon_fill(64, [[-2, -2], [2, -2], [2, 0], [0, 0], [0, 2], [-2, 2]], "polished_andesite");
            // 6. Hollow onion dome surface of revolution
            hollow_revolve(16, 0, [[64, 4.0], [67, 5.0], [70, 2.0], [72, 0.5]], 1.2, "oxidized_copper");
            // 7. Twisted tapered spire loft
            loft_y(-16, 0, 64, 4.0, 2.5, 70, 2.0, 1.5, 45.0, true, "quartz_block");
            // 8. Implicit SDF smooth-union sculpture
            let d = smin(sd_sphere(0.0, 0.0, 0.0, 2.0), sd_box(1.5, 0.0, 0.0, 1.5, 1.5, 1.5), 1.0);
            let dt = sd_torus(4.0, 0.0, 0.0, 4.0, 1.0);
            let dc = sd_capsule(0.0, 2.0, 0.0, 0.0, 0.0, 0.0, 0.0, 4.0, 0.0, 0.5);
            if d < 0.0 && dt < 0.0 && dc < 0.0 {
                set(0, 75, 0, "gold_block");
            }
            "ok"
        "#;
        let (rep, dirty) = op_eval_sculpt(
            &w,
            &json!({
                "code": script,
                "label": "arch_geom_dsl",
                "part_id": "custom_dsl_pavilion",
                "auto_resolve": true
            }),
            None,
        )
        .expect("programmable arch geometry script should succeed");

        assert!(rep.ok);
        assert_eq!(rep.part_id.as_deref(), Some("custom_dsl_pavilion"));
        assert!(rep.bounds.is_some());
        assert!(rep.resolved_blocks.is_some());
        assert!(rep.blocks_written > 100);
        assert!(!dirty.is_empty());

        let world = w.read();
        let spec_at = |x: i32, y: i32, z: i32| -> String {
            let id = world.get_id(x, y, z);
            if id == 0 {
                "minecraft:air".to_string()
            } else {
                world.palette.vis(id).full_spec.clone()
            }
        };
        // Verify mirror_x flipped east -> west on (-4, 65, 0)
        assert!(
            spec_at(4, 65, 0).contains("facing=east"),
            "orig stair: {}",
            spec_at(4, 65, 0)
        );
        assert!(
            spec_at(-4, 65, 0).contains("facing=west"),
            "mirrored stair must flip facing=west: {}",
            spec_at(-4, 65, 0)
        );
        // Verify 4-way radial_set placed all 4 quadrants and rotated facings
        assert!(spec_at(3, 65, 0).contains("oak_stairs"));
        assert!(spec_at(0, 65, 3).contains("facing=east"));
        assert!(spec_at(-3, 65, 0).contains("facing=south"));
        assert!(spec_at(0, 65, -3).contains("facing=west"));
        // Verify SDF condition evaluated accurately
        assert!(
            spec_at(0, 75, 0).contains("gold_block"),
            "got {}",
            spec_at(0, 75, 0)
        );
        // Verify hollow_revolve left center hollow at (16, 67, 0) while wall at (21, 67, 0) is solid
        assert_eq!(spec_at(16, 67, 0), "minecraft:air");
        assert!(
            spec_at(21, 67, 0).contains("oxidized_copper"),
            "got {}",
            spec_at(21, 67, 0)
        );
        // Verify named part was registered
        assert!(world.parts.contains_key("custom_dsl_pavilion"));
    }
}
