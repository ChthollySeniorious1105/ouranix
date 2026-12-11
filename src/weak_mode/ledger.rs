use super::heuristics::{estimate_local_ground_y, is_foliage_or_nature, is_terrain_base};
use super::*;

/// Compact 3-panel ASCII visual sight (Top-Down Footprint + Front X-Y Skyline + Side Z-Y Skyline)
/// so even pure-text / weak-vision models directly SEE their silhouette proportions & rhythm!
pub(super) fn build_compact_silhouette_ascii(world: &World, b: [i32; 6], ground_y: i32) -> Value {
    let [x0, _y0, z0, x1, y1, z1] = b;
    let px0 = x0 - 2;
    let px1 = x1 + 2;
    let pz0 = z0 - 2;
    let pz1 = z1 + 2;
    let py0 = (ground_y).min(_y0);
    let py1 = y1.max(py0 + 4);

    let sx = (px1 - px0 + 1).max(1);
    let sy = (py1 - py0 + 1).max(1);
    let sz = (pz1 - pz0 + 1).max(1);

    let gw = sx.min(26) as usize;
    let gd = sz.min(14) as usize;
    let gh = sy.min(11) as usize;

    // 1. Top-Down Footprint Map ('.' sky, '~' water, ',' ground, 't' tree, '1..9/#' arch height tier)
    let mut top_rows = Vec::with_capacity(gd);
    for rz in 0..gd {
        let wz0 = pz0 + (rz as i32 * sz) / gd as i32;
        let wz1 = (pz0 + ((rz + 1) as i32 * sz) / gd as i32 - 1).max(wz0);
        let mut line = String::with_capacity(gw);
        for rx in 0..gw {
            let wx0 = px0 + (rx as i32 * sx) / gw as i32;
            let wx1 = (px0 + ((rx + 1) as i32 * sx) / gw as i32 - 1).max(wx0);
            let mut best_arch = i32::MIN;
            let mut has_tree = false;
            let mut has_water = false;
            let mut has_ground = false;
            for wz in wz0..=wz1 {
                for wx in wx0..=wx1 {
                    for wy in (py0..=py1).rev() {
                        let id = world.get_id(wx, wy, wz);
                        if id == 0 {
                            continue;
                        }
                        let vis = world.palette.vis(id);
                        let bn = vis.base_name.as_str();
                        if vis.is_water {
                            has_water = true;
                        } else if is_foliage_or_nature(bn) {
                            has_tree = true;
                        } else if wy > ground_y && !is_terrain_base(bn) {
                            best_arch = best_arch.max(wy - ground_y);
                        } else {
                            has_ground = true;
                        }
                        break;
                    }
                }
            }
            let ch = if best_arch > 0 {
                let tier = ((best_arch as f32 / (sy.max(1) as f32)) * 9.0).ceil() as i32;
                match tier.clamp(1, 10) {
                    1..=9 => char::from_digit(tier as u32, 10).unwrap_or('#'),
                    _ => '#',
                }
            } else if has_tree {
                't'
            } else if has_water {
                '~'
            } else if has_ground {
                ','
            } else {
                '.'
            };
            line.push(ch);
        }
        top_rows.push(line);
    }

    // 2. Front X-Y Skyline (looking North: '#' solid arch, '^' subblock/eave/slope, 't' tree, '~' water, '.' sky)
    let mut front_rows = Vec::with_capacity(gh);
    for ry in (0..gh).rev() {
        let wy0 = py0 + (ry as i32 * sy) / gh as i32;
        let wy1 = (py0 + ((ry + 1) as i32 * sy) / gh as i32 - 1).max(wy0);
        let mut line = String::with_capacity(gw);
        for rx in 0..gw {
            let wx0 = px0 + (rx as i32 * sx) / gw as i32;
            let wx1 = (px0 + ((rx + 1) as i32 * sx) / gw as i32 - 1).max(wx0);
            let mut has_solid = false;
            let mut has_sub = false;
            let mut has_tree = false;
            let mut has_water = false;
            let z_step = (sz / 18).max(1);
            'cell_f: for wy in wy0..=wy1 {
                for wx in wx0..=wx1 {
                    let mut wz = pz0;
                    while wz <= pz1 {
                        let id = world.get_id(wx, wy, wz);
                        if id != 0 {
                            let vis = world.palette.vis(id);
                            let bn = vis.base_name.as_str();
                            if vis.is_water {
                                has_water = true;
                            } else if is_foliage_or_nature(bn) {
                                has_tree = true;
                            } else if wy > ground_y && !is_terrain_base(bn) {
                                if vis.shape == BlockShape::FullCube {
                                    has_solid = true;
                                    break 'cell_f;
                                } else {
                                    has_sub = true;
                                }
                            }
                        }
                        wz += z_step;
                    }
                }
            }
            line.push(if has_solid {
                '#'
            } else if has_sub {
                '^'
            } else if has_tree {
                't'
            } else if has_water {
                '~'
            } else {
                '.'
            });
        }
        front_rows.push(line);
    }

    // 3. Side Z-Y Skyline (looking East)
    let mut side_rows = Vec::with_capacity(gh);
    for ry in (0..gh).rev() {
        let wy0 = py0 + (ry as i32 * sy) / gh as i32;
        let wy1 = (py0 + ((ry + 1) as i32 * sy) / gh as i32 - 1).max(wy0);
        let mut line = String::with_capacity(gd);
        for rz in 0..gd {
            let wz0 = pz0 + (rz as i32 * sz) / gd as i32;
            let wz1 = (pz0 + ((rz + 1) as i32 * sz) / gd as i32 - 1).max(wz0);
            let mut has_solid = false;
            let mut has_sub = false;
            let mut has_tree = false;
            let mut has_water = false;
            let x_step = (sx / 18).max(1);
            'cell_s: for wy in wy0..=wy1 {
                for wz in wz0..=wz1 {
                    let mut wx = px0;
                    while wx <= px1 {
                        let id = world.get_id(wx, wy, wz);
                        if id != 0 {
                            let vis = world.palette.vis(id);
                            let bn = vis.base_name.as_str();
                            if vis.is_water {
                                has_water = true;
                            } else if is_foliage_or_nature(bn) {
                                has_tree = true;
                            } else if wy > ground_y && !is_terrain_base(bn) {
                                if vis.shape == BlockShape::FullCube {
                                    has_solid = true;
                                    break 'cell_s;
                                } else {
                                    has_sub = true;
                                }
                            }
                        }
                        wx += x_step;
                    }
                }
            }
            line.push(if has_solid {
                '#'
            } else if has_sub {
                '^'
            } else if has_tree {
                't'
            } else if has_water {
                '~'
            } else {
                '.'
            });
        }
        side_rows.push(line);
    }

    json!({
        "legend": "top: .=air ~=water ,=ground t=tree 1-9/#=arch height | skyline: #=solid ^=eave/subblock t=tree ~=water .=sky",
        "top_footprint": top_rows,
        "front_skyline": front_rows,
        "side_skyline": side_rows,
    })
}

// ============================================================================
// Zero-Sample 6-Stage Weak-Model Coach (`WeakCraftLedger`)
// ============================================================================

#[derive(Default, Clone)]
pub(super) struct WeakWorldLedger {
    world_uid: u64,
    stages_triggered: HashSet<&'static str>,
    last_craft_verdict: Option<String>,
    last_craft_revision: u64,
    last_access: u64,
}

pub(super) const MAX_WEAK_LEDGER_WORLDS: usize = 64;

pub(super) const ALL_STAGES: [&str; 6] = [
    "S1_site_ground",
    "S2_massing_roof",
    "S3_facade_relief",
    "S4_weathering_ao",
    "S5_landscape_life",
    "S6_craft_gate",
];

/// Per-`AppState` bounded 6-stage weak-mode progress ledger (zero process-global mutable singletons).
#[derive(Default)]
pub struct WeakLedger {
    inner: Mutex<HashMap<String, WeakWorldLedger>>,
    clock: AtomicU64,
}

impl WeakLedger {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(HashMap::new()),
            clock: AtomicU64::new(1),
        }
    }

    fn evict_if_needed(map: &mut HashMap<String, WeakWorldLedger>, keep_id: &str) {
        while map.len() > MAX_WEAK_LEDGER_WORLDS {
            let oldest = map
                .iter()
                .filter(|(k, _)| k.as_str() != keep_id)
                .min_by_key(|(_, v)| v.last_access)
                .map(|(k, _)| k.clone());
            match oldest {
                Some(k) => {
                    map.remove(&k);
                }
                None => break,
            }
        }
    }

    /// Remove a deleted or reset world from this `AppState`'s weak-mode ledger.
    pub fn clear_world(&self, world_id: &str) {
        self.inner.lock().remove(world_id);
    }

    pub fn world_count(&self) -> usize {
        self.inner.lock().len()
    }

    pub fn mark_stage(&self, world: &World, world_id: &str, stage: &'static str) {
        let mut map = self.inner.lock();
        let tick = self.clock.fetch_add(1, Ordering::Relaxed);
        if !map.contains_key(world_id) {
            Self::evict_if_needed(&mut map, world_id);
        }
        let entry = map
            .entry(world_id.to_string())
            .or_insert_with(|| WeakWorldLedger {
                world_uid: world.uid,
                last_access: tick,
                ..Default::default()
            });
        entry.last_access = tick;
        if entry.world_uid != world.uid {
            *entry = WeakWorldLedger {
                world_uid: world.uid,
                last_access: tick,
                ..Default::default()
            };
        }
        entry.stages_triggered.insert(stage);
        Self::evict_if_needed(&mut map, world_id);
    }

    pub fn record_progress(
        &self,
        world: &World,
        world_id: &str,
        tool: &str,
        args: &Value,
        res: &Value,
    ) {
        let mut map = self.inner.lock();
        let tick = self.clock.fetch_add(1, Ordering::Relaxed);
        if !map.contains_key(world_id) {
            Self::evict_if_needed(&mut map, world_id);
        }
        let entry = map
            .entry(world_id.to_string())
            .or_insert_with(|| WeakWorldLedger {
                world_uid: world.uid,
                last_access: tick,
                ..Default::default()
            });
        entry.last_access = tick;
        if entry.world_uid != world.uid || tool == "ouranix_new_world" {
            *entry = WeakWorldLedger {
                world_uid: world.uid,
                last_access: tick,
                ..Default::default()
            };
        }

        match tool {
            "ouranix_sculpt_terrain" | "ouranix_erode_terrain" | "ouranix_terrain_brush" => {
                entry.stages_triggered.insert("S1_site_ground");
            }
            "ouranix_build_structure" => {
                let kind = args
                    .get("kind")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_ascii_lowercase();
                match kind.as_str() {
                    "garden_path" | "site_grounding" | "plinth" => {
                        entry.stages_triggered.insert("S1_site_ground");
                    }
                    "hall_box" | "cyl_tower" | "courtyard_wall" => {
                        entry.stages_triggered.insert("S2_massing_roof");
                        if !args
                            .get("detail_level")
                            .and_then(|v| v.as_str())
                            .map(|s| s.eq_ignore_ascii_case("plain"))
                            .unwrap_or(false)
                        {
                            entry.stages_triggered.insert("S3_facade_relief");
                        }
                    }
                    "cga_facade" | "morphogen_spec" => {
                        entry.stages_triggered.insert("S2_massing_roof");
                        entry.stages_triggered.insert("S3_facade_relief");
                    }
                    "roof_gable" | "roof_hip" | "roof_spire" | "roof_dome" | "roof_pagoda"
                    | "east_asian_roof" | "cruciform_xieshan" | "parametric_roof"
                    | "multi_wing_roof" | "macro_massing" => {
                        entry.stages_triggered.insert("S2_massing_roof");
                    }
                    "tree" | "custom_tree" | "botanical_tree" | "garden_rock" | "waterfall"
                    | "garden_bridge" | "interior_structure" => {
                        entry.stages_triggered.insert("S5_landscape_life");
                    }
                    _ => {
                        entry.stages_triggered.insert("S2_massing_roof");
                    }
                }
            }
            "ouranix_template" => {
                let act = args.get("action").and_then(|v| v.as_str()).unwrap_or("");
                if matches!(act, "place_detail" | "paste" | "snap" | "scatter") {
                    entry.stages_triggered.insert("S3_facade_relief");
                }
            }
            "ouranix_replace_blocks" => {
                entry.stages_triggered.insert("S4_weathering_ao");
            }
            "ouranix_scatter_forest" => {
                entry.stages_triggered.insert("S5_landscape_life");
            }
            "ouranix_fix" => {
                if let Some(txt) = res
                    .get("content")
                    .and_then(|c| c.as_array())
                    .and_then(|a| a.first())
                    .and_then(|i| i.get("text"))
                    .and_then(|t| t.as_str())
                    && let Ok(j) = serde_json::from_str::<Value>(txt)
                    && let Some(v) = j
                        .get("after")
                        .and_then(|a| a.get("verdict"))
                        .and_then(|x| x.as_str())
                {
                    entry.last_craft_verdict = Some(v.to_string());
                    entry.last_craft_revision = world.revision;
                    if v == "PASS" {
                        entry.stages_triggered.insert("S6_craft_gate");
                    }
                }
            }
            "ouranix_inspect_region" => {
                let mode = args
                    .get("mode")
                    .and_then(|v| v.as_str())
                    .unwrap_or("audit_craft");
                if mode == "audit_craft"
                    && let Some(txt) = res
                        .get("content")
                        .and_then(|c| c.as_array())
                        .and_then(|a| a.first())
                        .and_then(|i| i.get("text"))
                        .and_then(|t| t.as_str())
                    && let Ok(j) = serde_json::from_str::<Value>(txt)
                    && let Some(v) = j.get("verdict").and_then(|x| x.as_str())
                {
                    entry.last_craft_verdict = Some(v.to_string());
                    entry.last_craft_revision = world.revision;
                    if v == "PASS" {
                        entry.stages_triggered.insert("S6_craft_gate");
                    }
                }
            }
            _ => {}
        }
    }

    /// Build strictly zero-sample `_weak_coach` guidance: reports stage checklist, live bounds,
    /// and the open craft objective for the next missing stage so the model invents 100% of the design!
    pub fn build_coach_hint(&self, world: &World, world_id: &str) -> Value {
        let ledger = self.inner.lock().get(world_id).cloned().unwrap_or_default();

        let mut completed: Vec<&'static str> = Vec::new();
        let mut missing: Vec<&'static str> = Vec::new();
        for st in ALL_STAGES {
            let done = if st == "S6_craft_gate" {
                ledger.last_craft_verdict.as_deref() == Some("PASS")
                    && ledger.last_craft_revision == world.revision
            } else {
                ledger.stages_triggered.contains(st)
            };
            if done {
                completed.push(st);
            } else {
                missing.push(st);
            }
        }

        let raw_b = world
            .arch_edit_bounds
            .or_else(|| world.occupied_bounds())
            .unwrap_or([-16, 64, -16, 16, 80, 16]);
        let gy_est = estimate_local_ground_y(world, raw_b, world.arch_edit_bounds);
        let b = [
            raw_b[0],
            (gy_est + 1).max(raw_b[1]),
            raw_b[2],
            raw_b[3],
            raw_b[4].max(gy_est + 2),
            raw_b[5],
        ];

        let (next_stage, rec_tool, objective) = match missing.first().copied() {
            Some("S1_site_ground") => (
                "S1_site_ground",
                "ouranix_sculpt_terrain / ouranix_build_structure(kind='garden_path'|'plinth')",
                "Establish grounded terrain, site elevation, or circulation paths tailored to your theme (avoid a flat monotone floor).",
            ),
            Some("S2_massing_roof") => (
                "S2_massing_roof",
                "ouranix_build_structure",
                "Compose multi-height architectural volumes & matching roofs with your own cohesive wall/trim/pillar/roof palette.",
            ),
            Some("S3_facade_relief") => (
                "S3_facade_relief",
                "ouranix_build_structure / ouranix_template",
                "Ensure real 3D exterior depth (pilasters, framed recessed openings, eaves, or micro-details fitting your style).",
            ),
            Some("S4_weathering_ao") => (
                "S4_weathering_ao",
                "ouranix_replace_blocks",
                "Break up uniform surfaces with your own 3-5 thematically cohesive weathered/tonal blocks (`to_palette` or CIELAB `gradient_stops` + `gradient_mode='baked_ao'|'macro_tripartite'`).",
            ),
            Some("S5_landscape_life") => (
                "S5_landscape_life",
                "ouranix_build_structure(kind='tree'|'garden_rock'|'waterfall'|'interior_structure')",
                "Bring the scene to life with custom botanical trees/garden elements, furnished interiors, and atmospheric lighting matching your setting.",
            ),
            Some("S6_craft_gate") => (
                "S6_craft_gate",
                "ouranix_resolve_world -> ouranix_inspect_region(mode='audit_craft')",
                "Run `ouranix_resolve_world` then `ouranix_inspect_region(mode='audit_craft')` and fix any reported defects until `verdict == 'PASS'`.",
            ),
            _ => (
                "COMPLETE",
                "ouranix_capture_camera / ouranix_export_world",
                "All 6 craft stages verified PASS! Ready to render final check or export.",
            ),
        };

        json!({
            "profile": "weak",
            "status": if missing.is_empty() { "COMPLETE" } else { "INCOMPLETE_DO_NOT_STOP_YET" },
            "progress": format!("{}/6", completed.len()),
            "completed": completed,
            "missing": missing,
            "live_bounds": b,
            "next_stage": {
                "stage": next_stage,
                "recommended_tool": rec_tool,
                "objective": objective
            }
        })
    }

    /// Compact receipt attachment for the internal Pure-TCP craft-gated path:
    /// strips redundant full `world` snapshots on write tools and emits a crisp compact `_weak_coach`
    /// so write receipts stay <= 1.5 KB (preserving token budget for Flash/7B models!).
    pub fn attach_coach(&self, world: &World, world_id: &str, tool: &str, res: &mut Value) {
        let full_coach = self.build_coach_hint(world, world_id);
        let is_compact_write = matches!(
            tool,
            "ouranix_build_structure"
                | "ouranix_fill_box"
                | "ouranix_set_blocks"
                | "ouranix_replace_blocks"
                | "ouranix_sculpt_terrain"
                | "ouranix_build_rotated"
                | "ouranix_resolve_world"
                | "ouranix_sky_island"
                | "ouranix_scatter_forest"
                | "ouranix_undo"
        );
        let coach = if is_compact_write {
            json!({
                "progress": full_coach["progress"],
                "next_stage": {
                    "stage": full_coach["next_stage"]["stage"],
                    "recommended_tool": full_coach["next_stage"]["recommended_tool"],
                },
                "live_bounds": full_coach["live_bounds"],
            })
        } else {
            full_coach
        };
        if let Some(arr) = res.get_mut("content").and_then(|v| v.as_array_mut()) {
            for item in arr.iter_mut() {
                if item.get("type").and_then(|t| t.as_str()) == Some("text")
                    && let Some(txt) = item.get("text").and_then(|t| t.as_str())
                    && let Ok(mut parsed) = serde_json::from_str::<Value>(txt)
                    && let Some(obj) = parsed.as_object_mut()
                {
                    if is_compact_write {
                        obj.remove("world");
                    }
                    obj.insert("_weak_coach".to_string(), coach);
                    let serialized = if is_compact_write {
                        serde_json::to_string(&parsed).unwrap_or_default()
                    } else {
                        serde_json::to_string_pretty(&parsed).unwrap_or_default()
                    };
                    item["text"] = Value::String(serialized);
                    return;
                }
            }
            arr.push(json!({
                "type": "text",
                "text": serde_json::to_string(&json!({ "_weak_coach": coach })).unwrap_or_default()
            }));
        }
    }

    pub fn enforce_export_gate(
        &self,
        world: &World,
        world_id: &str,
        _args: &Value,
    ) -> Result<(), Value> {
        // Hard quality gate: AI models in Weak Mode CANNOT bypass `audit_craft` via tool parameters.
        // Human users can always export directly from Ouranix Studio Web UI (`/api/export*`) at any time.
        let audit = run_craft_audit(world, &json!({}))
            .unwrap_or_else(|e| json!({ "verdict": "FAIL", "error": e }));
        let verdict = audit
            .get("verdict")
            .and_then(|v| v.as_str())
            .unwrap_or("FAIL");
        let coach = self.build_coach_hint(world, world_id);
        let missing_stages: Vec<String> = coach
            .get("missing")
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(|s| s.to_string()))
                    .filter(|s| s != "S6_craft_gate")
                    .collect()
            })
            .unwrap_or_default();

        // World geometry is the single source of truth: once `audit_craft` verifies the actual 3D voxels
        // and returns `verdict == "PASS"` (`export_allowed == true`), export MUST succeed rather than
        // contradicting `assert_craft_pass()` over a synthetic tool-call checklist.
        if verdict == "PASS" {
            return Ok(());
        }

        let gate_msg = "Export blocked by Pure-TCP Craft Gate until all 6 craft stages & `audit_craft` PASS. Complete the missing stages using your own style & palette, then re-run `ouranix_inspect_region(mode='audit_craft')`.";
        let gate_fix = "Run `ouranix_resolve_world`, fix blocking defects via `ouranix_fix`, and re-check `ouranix_inspect_region(mode='audit_craft')` until `verdict == PASS`.";
        Err(json!({
            "isError": true,
            "error": {
                "code": "CRAFT_GATE_FAILED",
                "message": gate_msg,
                "fix": gate_fix
            },
            "content": [{
                "type": "text",
                "text": serde_json::to_string_pretty(&json!({
                    "ok": false,
                    "code": "CRAFT_GATE_FAILED",
                    "blocked_by": "WEAK_MODE_CRAFT_GATE",
                    "verdict": "INCOMPLETE_CRAFT",
                    "world_id": world_id,
                    "message": gate_msg,
                    "fix": gate_fix,
                    "missing_stages": missing_stages,
                    "craft_audit": audit,
                    "_weak_coach": coach
                })).unwrap_or_default()
            }]
        }))
    }
}
