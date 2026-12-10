// Copyright (c) 2026 Ouranix Contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Deterministic build recipe format (`.recipe.json` — `ouranix.recipe.v1`) and offline
//! in-process replay engine (`ouranix replay`).
//!
//! Stores seed, MC version, optional prompt/author metadata, and ordered MCP / Pure-TCP steps
//! (supporting `$seed`, `$seed+N`, `$var.field` from `save_as`, and `@part.anchor` elevation refs)
//! so anyone can reproduce another creator's build bit-for-bit with one CLI command.

use crate::audit_log::AuditLogger;
use crate::projects::{WorkflowManager, encode_world_ovz_with_mods};
use crate::server::{AppState, HttpRateLimiter, OuranixUserConfig};
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub const RECIPE_SCHEMA_V1: &str = "ouranix.recipe.v1";
pub const MAX_RECORDED_RECIPE_STEPS: usize = 1000;

fn default_schema() -> String {
    RECIPE_SCHEMA_V1.to_string()
}

fn default_mc_version() -> String {
    "1.21.11".to_string()
}

fn default_seed() -> u64 {
    2026
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecipeExpectedMetrics {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub non_air_blocks: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audit_verdict: Option<String>,
    #[serde(
        default,
        alias = "min_craft_score",
        skip_serializing_if = "Option::is_none"
    )]
    pub min_structural_score: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecipeStep {
    /// Pure-TCP op name (e.g. `sculpt_terrain`, `build_structure`, `palette_harmony`, `sculpt_stream`, `soften_edges`, `resolve_world`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub op: Option<String>,
    /// Canonical MCP tool name (e.g. `ouranix_build_structure`, `ouranix_fill_box`, `ouranix_replace_blocks`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool: Option<String>,
    /// Optional named spatial part ID (`@<part_id>.top_y` / `@<part_id>.roof_y` usable by later steps).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part_id: Option<String>,
    /// Optional variable binding capturing this step's output data (e.g. `save_as: "pal"` -> `$pal.wall`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub save_as: Option<String>,
    /// Optional SHA-256 of the active `refspec.json` under which this build step was executed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refspec_sha256: Option<String>,
    #[serde(default)]
    pub args: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecipeFile {
    #[serde(default = "default_schema")]
    pub schema: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ouranix_version: Option<String>,
    #[serde(default = "default_mc_version")]
    pub mc_version: String,
    #[serde(default = "default_seed")]
    pub seed: u64,
    /// Optional SHA-256 of the persisted `refspec.json` binding this build recipe to its source reference photo(s).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refspec_sha256: Option<String>,
    /// Optional list of source reference image digests (`{ path, sha256, view }`) for reproducibility.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reference_images: Vec<crate::refspec::RefSourceImage>,
    /// Optional embedded `RefSpec` contract rehydrated automatically during `ouranix replay`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refspec: Option<crate::refspec::RefSpec>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub vars: BTreeMap<String, Value>,
    pub steps: Vec<RecipeStep>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_metrics: Option<RecipeExpectedMetrics>,
}

#[derive(Debug, Clone)]
pub struct ReplayOptions {
    pub data_dir: PathBuf,
    pub seed_override: Option<u64>,
    pub out_dir: Option<PathBuf>,
    pub export_formats: Vec<String>,
    pub render_out: Option<PathBuf>,
    pub render_view: String,
    pub render_quality: String,
    pub render_width: u32,
    pub render_height: u32,
    pub no_gpu: bool,
    pub run_audit: bool,
    pub strict: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ReplayStepOutcome {
    pub index: usize,
    pub action: String,
    pub transport: &'static str,
    pub ok: bool,
    /// Explicit outcome status: `"ok"` | `"timeout"` | `"fail"` (keeps TIMEOUT separate from FAIL).
    pub status: &'static str,
    pub duration_ms: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timeout_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_operations: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ReplayReport {
    pub ok: bool,
    pub schema: String,
    pub name: String,
    pub mc_version: String,
    pub seed: u64,
    pub steps_executed: usize,
    pub timeout_count: usize,
    pub fail_count: usize,
    pub non_air_blocks: usize,
    pub chunk_count: usize,
    pub unique_states: usize,
    pub parts_count: usize,
    pub voxel_sha256: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audit: Option<Value>,
    pub metrics_matched: bool,
    pub metric_mismatches: Vec<String>,
    pub exported_files: Vec<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rendered_png: Option<Value>,
    pub steps: Vec<ReplayStepOutcome>,
}

/// Returns `true` if an MCP tool name mutates world geometry/state and should be recorded in a recipe.
pub fn is_recordable_mcp_tool(tool: &str) -> bool {
    matches!(
        tool,
        "ouranix_sculpt_terrain"
            | "ouranix_erode_terrain"
            | "ouranix_terrain_brush"
            | "ouranix_sky_island"
            | "ouranix_scatter_forest"
            | "ouranix_set_biome"
            | "ouranix_build_structure"
            | "ouranix_build_blueprint"
            | "ouranix_sculpt_curve"
            | "ouranix_build_rotated"
            | "ouranix_eval_sculpt"
            | "ouranix_fill_box"
            | "ouranix_set_blocks"
            | "ouranix_replace_blocks"
            | "ouranix_set_block_entity"
            | "ouranix_resolve_world"
            | "ouranix_fix"
            | "ouranix_set_mc_version"
    )
}

/// Returns `true` if a Pure-TCP op mutates world geometry/state and should be recorded in a recipe.
pub fn is_recordable_tcp_op(op: &str) -> bool {
    matches!(
        op,
        "sculpt_terrain"
            | "terrain"
            | "erode_terrain"
            | "terrain_brush"
            | "sky_island"
            | "scatter_forest"
            | "set_biome"
            | "build_structure"
            | "hall"
            | "tower"
            | "facade"
            | "colonnade"
            | "vault"
            | "roof_curved"
            | "roof_multi_wing"
            | "roof_east_asian"
            | "build_rotated"
            | "rotated"
            | "sculpt_curve"
            | "curve"
            | "fill_box"
            | "set_blocks"
            | "replace_blocks"
            | "replace"
            | "sculpt_stream"
            | "stream"
            | "soften_edges"
            | "resolve_world"
            | "auto_repair"
            | "fix"
            | "pipe"
    )
}

fn lookup_var_path<'a>(vars: &'a BTreeMap<String, Value>, expr: &str) -> Option<&'a Value> {
    let mut parts = expr.split('.');
    let root_key = parts.next()?;
    let mut cur = vars.get(root_key)?;
    for seg in parts {
        if let Ok(idx) = seg.parse::<usize>() {
            cur = cur.get(idx)?;
        } else {
            cur = cur.get(seg)?;
        }
    }
    Some(cur)
}

/// Resolve `$seed`, `$seed+N`, `$seed-N`, and `$var.field` references recursively inside recipe args.
/// Leaves `@part.anchor` references untouched for `TcpPartLedger` resolution during execution.
pub fn resolve_recipe_vars(val: &Value, seed: u64, vars: &BTreeMap<String, Value>) -> Value {
    match val {
        Value::String(s) => {
            let trimmed = s.trim();
            if trimmed == "$seed" {
                return json!(seed);
            }
            if let Some(rest) = trimmed.strip_prefix("$seed+")
                && let Ok(delta) = rest.trim().parse::<u64>()
            {
                return json!(seed.wrapping_add(delta));
            }
            if let Some(rest) = trimmed.strip_prefix("$seed-")
                && let Ok(delta) = rest.trim().parse::<u64>()
            {
                return json!(seed.saturating_sub(delta));
            }
            if let Some(expr) = trimmed.strip_prefix('$')
                && !expr.is_empty()
                && !expr.contains(char::is_whitespace)
                && let Some(found) = lookup_var_path(vars, expr)
            {
                return found.clone();
            }
            Value::String(s.clone())
        }
        Value::Array(items) => Value::Array(
            items
                .iter()
                .map(|v| resolve_recipe_vars(v, seed, vars))
                .collect(),
        ),
        Value::Object(map) => {
            let mut out = serde_json::Map::with_capacity(map.len());
            for (k, v) in map {
                out.insert(k.clone(), resolve_recipe_vars(v, seed, vars));
            }
            Value::Object(out)
        }
        other => other.clone(),
    }
}

pub fn load_recipe_file(path: &Path) -> Result<RecipeFile, String> {
    let raw = fs::read_to_string(path)
        .map_err(|e| format!("Failed to read recipe '{}': {}", path.display(), e))?;
    let recipe: RecipeFile = serde_json::from_str(&raw)
        .map_err(|e| format!("Invalid recipe JSON in '{}': {}", path.display(), e))?;
    if !recipe.schema.starts_with("ouranix.recipe.") {
        return Err(format!(
            "Unsupported recipe schema '{}' (expected '{}')",
            recipe.schema, RECIPE_SCHEMA_V1
        ));
    }
    if recipe.steps.is_empty() {
        return Err("Recipe contains 0 steps".to_string());
    }
    Ok(recipe)
}

fn build_isolated_replay_state(data_dir: &Path) -> (Arc<AppState>, PathBuf) {
    let assets_dir = data_dir.join("assets");
    let mods_dir = data_dir.join("mods");
    let library_dir = data_dir.join("library");
    let scratch = std::env::temp_dir().join(format!(
        "ouranix_replay_{}_{}",
        std::process::id(),
        crate::audit_log::now_unix_ms()
    ));
    let projects_dir = scratch.join("projects");
    let exports_dir = scratch.join("exports");
    let _ = fs::create_dir_all(&projects_dir);
    let _ = fs::create_dir_all(&exports_dir);

    let allow_auto_jar = std::env::var("OURANIX_NO_AUTO_MC_JAR")
        .map(|v| v.trim() != "1" && !v.eq_ignore_ascii_case("true"))
        .unwrap_or(true);
    let mod_reg = crate::mods::ModRegistry::init_with_auto_mc_jar(
        assets_dir.clone(),
        mods_dir,
        allow_auto_jar,
    );
    let lib_mgr =
        crate::library::AssetLibrary::init(library_dir, assets_dir.clone(), Some(&mod_reg));
    let mods = Arc::new(crate::lock_order::ModsRwLock::new(mod_reg));
    let library = Arc::new(crate::lock_order::LibraryRwLock::new(lib_mgr));
    let workflows = WorkflowManager::init(assets_dir.clone(), projects_dir, mods.clone());

    let state = Arc::new(AppState {
        workflows,
        mods,
        library,
        prompt_perturb: Arc::new(RwLock::new(Default::default())),
        user_config: Arc::new(RwLock::new(OuranixUserConfig::default())),
        config_path: scratch.join("ouranix_config.json"),
        sse_sessions: Arc::new(RwLock::new(std::collections::HashMap::new())),
        studio_jobs: Arc::new(RwLock::new(std::collections::HashMap::new())),
        assets_dir,
        exports_dir,
        web_dir: PathBuf::new(),
        port: 0,
        tcp_port: 0,
        allow_remote: false,
        trusted_proxy: false,
        auth_token: None,
        audit_log: Arc::new(AuditLogger::noop()),
        http_inflight_sem: Arc::new(tokio::sync::Semaphore::new(64)),
        http_rate_limiter: Arc::new(parking_lot::Mutex::new(HttpRateLimiter::for_mode(false))),
        tcp_part_ledger: Arc::new(crate::tcp_weak::TcpPartLedger::new()),
        capture_dedup: Arc::new(crate::mcp::CaptureDedupCache::new()),
        weak_ledger: Arc::new(crate::weak_mode::WeakLedger::new()),
        mutation_ledger: Arc::new(crate::mcp::MutationLedger::new()),
        auth_exchange: Arc::new(parking_lot::Mutex::new(
            crate::server::AuthExchangeStore::new(),
        )),
    });
    (state, scratch)
}

/// Compute a deterministic, order-independent SHA-256 digest of a world's voxels (by canonical
/// block spec string, independent of palette insertion order), biomes, block entities, and parts.
pub fn compute_world_voxel_sha256(world: &crate::world::World) -> String {
    let mut buf = Vec::with_capacity(64 * 1024);
    buf.extend_from_slice(b"OURANIX_VOXEL_SHA256_V1\0");

    let mut chunk_keys: Vec<(i32, i32)> = world.chunks.keys().copied().collect();
    chunk_keys.sort_unstable();
    for &(cx, cz) in &chunk_keys {
        let Some(col) = world.chunks.get(&(cx, cz)) else {
            continue;
        };
        if col.non_air == 0 {
            continue;
        }
        buf.extend_from_slice(b"C");
        buf.extend_from_slice(&cx.to_le_bytes());
        buf.extend_from_slice(&cz.to_le_bytes());
        buf.extend_from_slice(&col.biomes);

        let mut sec_keys: Vec<i32> = col.sections.keys().copied().collect();
        sec_keys.sort_unstable();
        for sy in sec_keys {
            let Some(sec) = col.sections.get(&sy) else {
                continue;
            };
            if sec.non_air == 0 {
                continue;
            }
            buf.extend_from_slice(b"S");
            buf.extend_from_slice(&sy.to_le_bytes());
            for (idx, &bid) in sec.blocks.iter().enumerate() {
                if bid == 0 {
                    continue;
                }
                let spec = world
                    .palette
                    .id_to_vis
                    .get(bid as usize)
                    .map(|v| v.full_spec.as_str())
                    .unwrap_or("minecraft:air");
                buf.extend_from_slice(&(idx as u16).to_le_bytes());
                buf.extend_from_slice(&(spec.len() as u16).to_le_bytes());
                buf.extend_from_slice(spec.as_bytes());
            }
        }
    }

    let mut be_keys: Vec<(i32, i32, i32)> = world.block_entities.keys().copied().collect();
    be_keys.sort_unstable();
    for pos in be_keys {
        if let Some(be) = world.block_entities.get(&pos) {
            buf.extend_from_slice(b"B");
            buf.extend_from_slice(&pos.0.to_le_bytes());
            buf.extend_from_slice(&pos.1.to_le_bytes());
            buf.extend_from_slice(&pos.2.to_le_bytes());
            let ser = serde_json::to_vec(be).unwrap_or_default();
            buf.extend_from_slice(&(ser.len() as u32).to_le_bytes());
            buf.extend_from_slice(&ser);
        }
    }

    for (pid, rec) in &world.parts {
        buf.extend_from_slice(b"P");
        buf.extend_from_slice(&(pid.len() as u16).to_le_bytes());
        buf.extend_from_slice(pid.as_bytes());
        for b in rec.bounds {
            buf.extend_from_slice(&b.to_le_bytes());
        }
        buf.extend_from_slice(&(rec.voxel_count as u64).to_le_bytes());
    }

    crate::base_atlas::sha256_bytes_hex(&buf)
}

/// Execute a `.recipe.json` deterministically in-process, optionally running `audit_craft`,
/// checking `expected_metrics`, exporting artifacts, and rendering an offline preview PNG.
pub async fn replay_recipe(
    recipe: &RecipeFile,
    opts: &ReplayOptions,
) -> Result<ReplayReport, String> {
    let seed = opts.seed_override.unwrap_or(recipe.seed);
    let (state, scratch) = build_isolated_replay_state(&opts.data_dir);
    let wid = crate::projects::sanitize_world_id(&recipe.name);
    let mut session_world = Some(wid.clone());
    let mut last_preview_hash: Option<String> = None;

    // Seed the fresh replay world with target name & MC version
    let init_req = json!({
        "id": 0,
        "op": "new_world",
        "world": wid,
        "args": {
            "name": recipe.name,
            "mc_version": recipe.mc_version
        }
    });
    let _ = crate::tcp_weak::handle_tcp_request(
        state.clone(),
        init_req,
        &mut session_world,
        &mut last_preview_hash,
    )
    .await;

    // Rehydrate embedded `refspec` into the fresh replay world + project `refspec.json`
    if let Some(ref spec) = recipe.refspec {
        let wf = state.workflows.get_or_create(Some(&wid), None);
        wf.world.write().refspec = Some(spec.clone());
        let _ = crate::refspec::save_refspec_to_project(&state.workflows.projects_dir, &wid, spec);
    }

    let mut vars = recipe.vars.clone();
    vars.insert("seed".to_string(), json!(seed));
    let mut step_outcomes = Vec::with_capacity(recipe.steps.len());

    for (idx, step) in recipe.steps.iter().enumerate() {
        let t0 = std::time::Instant::now();
        let resolved_args = resolve_recipe_vars(&step.args, seed, &vars);

        let use_mcp = step.op.is_none()
            && step.tool.as_deref().is_some_and(|t| {
                t.trim().starts_with("ouranix_") || t.trim().starts_with("ouranos_")
            });

        if use_mcp {
            let tool_name = step.tool.as_deref().unwrap_or("").trim();
            let mut args_obj = if resolved_args.is_object() {
                resolved_args
            } else {
                json!({})
            };
            if let Some(obj) = args_obj.as_object_mut() {
                obj.entry("world_id".to_string())
                    .or_insert_with(|| json!(wid));
                if let Some(ref pid) = step.part_id {
                    obj.entry("part_id".to_string())
                        .or_insert_with(|| json!(pid));
                }
                // Deterministic benchmark/replay invariant: default `ouranix_eval_sculpt` to
                // instruction/block-budget-only execution (`deterministic: true`, `timeout_ms: 0`)
                // unless the recipe step explicitly pins a wall-clock `timeout_ms`.
                if tool_name == "ouranix_eval_sculpt" && !obj.contains_key("timeout_ms") {
                    obj.entry("deterministic".to_string())
                        .or_insert_with(|| json!(true));
                }
            }
            let step_timeout_ms = args_obj.get("timeout_ms").and_then(|v| v.as_u64());
            let step_max_ops = args_obj.get("max_operations").and_then(|v| v.as_u64());
            match crate::mcp::execute_tool(state.clone(), tool_name, &args_obj, Some(&wid)).await {
                Ok(resp) => {
                    let parsed_opt = resp
                        .get("content")
                        .and_then(|c| c.as_array())
                        .and_then(|a| a.first())
                        .and_then(|x| x.get("text"))
                        .and_then(|t| t.as_str())
                        .and_then(|s| serde_json::from_str::<Value>(s).ok());
                    let eff_timeout = parsed_opt
                        .as_ref()
                        .and_then(|p| p.get("timeout_ms"))
                        .and_then(|v| v.as_u64())
                        .or(step_timeout_ms);
                    let eff_max_ops = parsed_opt
                        .as_ref()
                        .and_then(|p| p.get("max_operations"))
                        .and_then(|v| v.as_u64())
                        .or(step_max_ops);
                    if let Some(ref bind) = step.save_as {
                        vars.insert(bind.clone(), parsed_opt.unwrap_or(resp));
                    }
                    step_outcomes.push(ReplayStepOutcome {
                        index: idx,
                        action: tool_name.to_string(),
                        transport: "mcp",
                        ok: true,
                        status: "ok",
                        duration_ms: t0.elapsed().as_millis() as u64,
                        timeout_ms: eff_timeout,
                        max_operations: eff_max_ops,
                        error: None,
                    });
                }
                Err(e) => {
                    let is_timeout =
                        e.contains("RHAI_TIMEOUT") || e.contains("\"status\":\"TIMEOUT\"");
                    let _ = fs::remove_dir_all(&scratch);
                    return Err(format!(
                        "Replay step #{} ({}) {}: {}",
                        idx,
                        tool_name,
                        if is_timeout { "TIMEOUT" } else { "failed" },
                        e
                    ));
                }
            }
        } else {
            let op_name = step
                .op
                .as_deref()
                .or(step.tool.as_deref())
                .unwrap_or("")
                .trim();
            if op_name.is_empty() {
                let _ = fs::remove_dir_all(&scratch);
                return Err(format!(
                    "Replay step #{} is missing both `op` and `tool`",
                    idx
                ));
            }
            let mut frame = json!({
                "id": (idx + 1),
                "op": op_name,
                "world": wid,
                "args": resolved_args,
            });
            if let Some(ref pid) = step.part_id {
                frame["part_id"] = json!(pid);
            }
            let resp = crate::tcp_weak::handle_tcp_request(
                state.clone(),
                frame,
                &mut session_world,
                &mut last_preview_hash,
            )
            .await;
            let ok = resp.get("ok").and_then(|v| v.as_bool()).unwrap_or(false);
            if !ok {
                let msg = resp
                    .get("summary")
                    .and_then(|v| v.as_str())
                    .unwrap_or("unknown TCP op failure");
                let _ = fs::remove_dir_all(&scratch);
                return Err(format!(
                    "Replay step #{} ({}) failed: {}",
                    idx, op_name, msg
                ));
            }
            if let Some(ref bind) = step.save_as {
                let val = resp.get("data").cloned().unwrap_or(resp);
                vars.insert(bind.clone(), val);
            }
            step_outcomes.push(ReplayStepOutcome {
                index: idx,
                action: op_name.to_string(),
                transport: "tcp",
                ok: true,
                status: "ok",
                duration_ms: t0.elapsed().as_millis() as u64,
                timeout_ms: None,
                max_operations: None,
                error: None,
            });
        }
    }

    let wf = state.workflows.get_or_create(Some(&wid), None);
    let (non_air_blocks, chunk_count, unique_states, parts_count, voxel_sha256, audit_opt) = {
        let w = wf.world.read();
        let info = w.info();
        let unique_states = w.palette.spec_to_id.len();
        let parts_count = w.parts.len();
        let voxel_sha256 = compute_world_voxel_sha256(&w);
        let need_bench_score = recipe
            .expected_metrics
            .as_ref()
            .and_then(|e| e.min_structural_score)
            .is_some()
            || crate::weak_mode::benchmark_scoring_enabled();
        let audit = if opts.run_audit || recipe.expected_metrics.is_some() {
            Some(
                crate::weak_mode::run_craft_audit_with_options(&w, &json!({}), need_bench_score)
                    .unwrap_or_else(|e| json!({ "verdict": "FAIL", "error": e })),
            )
        } else {
            None
        };
        (
            info.non_air_blocks,
            info.chunk_count,
            unique_states,
            parts_count,
            voxel_sha256,
            audit,
        )
    };

    let mut metric_mismatches = Vec::new();
    if let Some(ref exp) = recipe.expected_metrics {
        if let Some(exp_blocks) = exp.non_air_blocks
            && exp_blocks != non_air_blocks
        {
            metric_mismatches.push(format!(
                "non_air_blocks mismatch: expected {}, got {}",
                exp_blocks, non_air_blocks
            ));
        }
        if let Some(ref exp_verdict) = exp.audit_verdict {
            let actual_v = audit_opt
                .as_ref()
                .and_then(|a| a.get("verdict"))
                .and_then(|v| v.as_str())
                .unwrap_or("UNKNOWN");
            if !actual_v.eq_ignore_ascii_case(exp_verdict) {
                metric_mismatches.push(format!(
                    "audit_verdict mismatch: expected '{}', got '{}'",
                    exp_verdict, actual_v
                ));
            }
        }
        if let Some(min_score) = exp.min_structural_score {
            let actual_score = audit_opt
                .as_ref()
                .and_then(|a| a.get("structural_score"))
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0);
            if actual_score < min_score {
                metric_mismatches.push(format!(
                    "structural_score {:.2} is below expected minimum {:.2}",
                    actual_score, min_score
                ));
            }
        }
    }

    // Export requested formats
    let mut exported_files = Vec::new();
    let expanded_formats: Vec<String> = {
        let mut fmts = Vec::new();
        for f in &opts.export_formats {
            let norm = f.trim().to_ascii_lowercase();
            if norm == "all" {
                for x in ["ouranix", "litematic", "schem", "blueprint-html"] {
                    fmts.push(x.to_string());
                }
            } else if !norm.is_empty() {
                fmts.push(norm);
            }
        }
        fmts
    };
    if !expanded_formats.is_empty() {
        let out_dir = opts
            .out_dir
            .clone()
            .unwrap_or_else(|| opts.data_dir.join("exports"));
        fs::create_dir_all(&out_dir)
            .map_err(|e| format!("Failed creating replay export dir: {}", e))?;
        let stem = crate::projects::sanitize_world_id(&recipe.name);
        let reg = state.mods.read();
        let w = wf.world.read();
        for fmt in expanded_formats {
            match fmt.as_str() {
                "ouranix" | "ovz" => {
                    let bytes = encode_world_ovz_with_mods(&w, Some(&reg))?;
                    let p = out_dir.join(format!("{}.ouranix", stem));
                    fs::write(&p, &bytes)
                        .map_err(|e| format!("Write '{}' failed: {}", p.display(), e))?;
                    exported_files.push(json!({
                        "format": "ouranix",
                        "path": p.to_string_lossy(),
                        "bytes": bytes.len()
                    }));
                }
                "litematic" => {
                    let mc_ver =
                        crate::mc_version::McVersion::parse(&recipe.mc_version).unwrap_or_default();
                    let res = crate::export_mca::export_litematic_with_version(
                        &w,
                        None,
                        &out_dir,
                        Some(&stem),
                        Some(mc_ver),
                        None,
                    )?;
                    exported_files.push(json!({ "format": "litematic", "result": res }));
                }
                "schem" => {
                    let mc_ver =
                        crate::mc_version::McVersion::parse(&recipe.mc_version).unwrap_or_default();
                    let res = crate::export_mca::export_schem_v3(
                        &w,
                        None,
                        &out_dir,
                        Some(&stem),
                        Some(mc_ver),
                    )?;
                    exported_files.push(json!({ "format": "schem", "result": res }));
                }
                "world" | "mca" => {
                    let mc_ver =
                        crate::mc_version::McVersion::parse(&recipe.mc_version).unwrap_or_default();
                    let res = crate::export_mca::export_world_mc12111(
                        &w,
                        &out_dir,
                        &state.assets_dir,
                        Some(&stem),
                        Some(mc_ver),
                    )
                    .map_err(|e| format!("Export world failed: {}", e))?;
                    exported_files.push(json!({ "format": "world", "result": res }));
                }
                "blueprint-html" | "blueprint_html" | "blueprint" => {
                    let res = crate::export_blueprint_html::export_blueprint_html(
                        &w,
                        &out_dir,
                        Some(&stem),
                        None,
                    )?;
                    exported_files.push(json!({ "format": "blueprint-html", "result": res }));
                }
                other => {
                    let _ = fs::remove_dir_all(&scratch);
                    return Err(format!(
                        "Unsupported replay --export format '{}'; expected ouranix | litematic | schem | world | blueprint-html | all",
                        other
                    ));
                }
            }
        }
    }

    // Optional offline PNG render
    let rendered_png = if let Some(ref png_path) = opts.render_out {
        let w = wf.world.read();
        let info = w.info();
        if let Some(b) = info.bounds {
            let _ = crate::gpu::init_gpu(&state.assets_dir, !opts.no_gpu);
            let bounds = [b.min_x, b.min_y, b.min_z, b.max_x, b.max_y, b.max_z];
            let rw = opts.render_width.clamp(160, 3840);
            let rh = opts.render_height.clamp(120, 2160);
            let aspect = (rw as f32) / (rh.max(1) as f32);
            let (cam, look_at, fov, max_dist) = crate::raycast::camera_for_named_view(
                bounds,
                &opts.render_view,
                "+z",
                false,
                52.0,
                aspect,
            );
            let settings = match opts.render_quality.trim().to_ascii_lowercase().as_str() {
                "vanilla" => crate::gpu::RenderSettings::vanilla(),
                "cinematic" => crate::gpu::RenderSettings::cinematic(),
                _ => crate::gpu::RenderSettings::standard(),
            };
            let cv = crate::raycast::CameraView {
                cam,
                look_at,
                fov_deg: fov,
                width: rw,
                height: rh,
                max_dist,
                time_of_day: "day",
                clip_y: None,
            };
            let meta = crate::raycast::render_camera_png_with_meta(&w, &cv, &settings, None);
            if let Some(parent) = png_path.parent()
                && !parent.as_os_str().is_empty()
            {
                let _ = fs::create_dir_all(parent);
            }
            fs::write(png_path, &meta.bytes)
                .map_err(|e| format!("Write render '{}' failed: {}", png_path.display(), e))?;
            Some(json!({
                "path": png_path.to_string_lossy(),
                "bytes": meta.bytes.len(),
                "renderer": meta.renderer,
                "width": rw,
                "height": rh
            }))
        } else {
            None
        }
    } else {
        None
    };

    let _ = fs::remove_dir_all(&scratch);
    let metrics_matched = metric_mismatches.is_empty();
    let timeout_count = step_outcomes
        .iter()
        .filter(|s| s.status == "timeout")
        .count();
    let fail_count = step_outcomes.iter().filter(|s| s.status == "fail").count();
    Ok(ReplayReport {
        ok: (!opts.strict || metrics_matched) && timeout_count == 0 && fail_count == 0,
        schema: recipe.schema.clone(),
        name: recipe.name.clone(),
        mc_version: recipe.mc_version.clone(),
        seed,
        steps_executed: step_outcomes.len(),
        timeout_count,
        fail_count,
        non_air_blocks,
        chunk_count,
        unique_states,
        parts_count,
        voxel_sha256,
        audit: audit_opt,
        metrics_matched,
        metric_mismatches,
        exported_files,
        rendered_png,
        steps: step_outcomes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_recipe_var_and_seed_resolution() {
        let mut vars = BTreeMap::new();
        vars.insert(
            "pal".to_string(),
            json!({ "wall": "calcite", "wall_ramp": ["white_concrete", "calcite"] }),
        );
        let input = json!({
            "seed": "$seed",
            "seed2": "$seed+3",
            "wall": "$pal.wall",
            "ramp": "$pal.wall_ramp",
            "first": "$pal.wall_ramp.0",
            "y": "@hall.roof_y"
        });
        let out = resolve_recipe_vars(&input, 2026, &vars);
        assert_eq!(out["seed"], 2026);
        assert_eq!(out["seed2"], 2029);
        assert_eq!(out["wall"], "calcite");
        assert_eq!(out["first"], "white_concrete");
        assert_eq!(out["y"], "@hall.roof_y");
    }

    #[test]
    fn test_deterministic_recipe_replay_end_to_end() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let recipe = RecipeFile {
            schema: RECIPE_SCHEMA_V1.to_string(),
            name: "ReplayTestCourtyard".to_string(),
            description: Some("Deterministic replay smoke test".to_string()),
            author: Some("Ouranix CI".to_string()),
            prompt: Some("Small stone courtyard pavilion with curved roof".to_string()),
            ouranix_version: Some(env!("CARGO_PKG_VERSION").to_string()),
            mc_version: "1.21.11".to_string(),
            seed: 2026,
            refspec_sha256: None,
            reference_images: Vec::new(),
            refspec: None,
            vars: BTreeMap::new(),
            steps: vec![
                RecipeStep {
                    op: Some("palette_harmony".into()),
                    tool: None,
                    part_id: None,
                    save_as: Some("pal".into()),
                    refspec_sha256: None,
                    args: json!({ "anchor": "#8C857B", "harmony": "analogous", "exclude_gravity": true }),
                },
                RecipeStep {
                    op: Some("sculpt_terrain".into()),
                    tool: None,
                    part_id: Some("site".into()),
                    save_as: None,
                    refspec_sha256: None,
                    args: json!({ "cx": 0, "cz": 0, "rx": 18, "rz": 18, "profile": "flat", "base_y": 63, "depth": 3, "seed": "$seed" }),
                },
                RecipeStep {
                    op: Some("build_structure".into()),
                    tool: None,
                    part_id: Some("hall".into()),
                    save_as: None,
                    refspec_sha256: None,
                    args: json!({
                        "kind": "hall_box", "cx": 0, "y": "@site.top_y", "cz": 0,
                        "w": 13, "h": 9, "d": 11,
                        "wall": "$pal.wall", "trim": "$pal.trim", "pillar": "$pal.foundation",
                        "foundation": "$pal.foundation", "porch_side": "south", "jetty": true
                    }),
                },
                RecipeStep {
                    op: Some("build_structure".into()),
                    tool: None,
                    part_id: Some("roof".into()),
                    save_as: None,
                    refspec_sha256: None,
                    args: json!({
                        "kind": "parametric_roof", "cx": 0, "y": "@hall.roof_y", "cz": 0,
                        "w": 15, "d": 13, "h": 6, "roof": "$pal.roof", "trim": "$pal.trim",
                        "profile": "concave", "overhang": 2.0
                    }),
                },
                RecipeStep {
                    op: Some("resolve_world".into()),
                    tool: None,
                    part_id: None,
                    save_as: None,
                    refspec_sha256: None,
                    args: json!({}),
                },
            ],
            expected_metrics: None,
        };
        let opts = ReplayOptions {
            data_dir: root,
            seed_override: None,
            out_dir: None,
            export_formats: vec![],
            render_out: None,
            render_view: "front_right".into(),
            render_quality: "standard".into(),
            render_width: 320,
            render_height: 180,
            no_gpu: true,
            run_audit: true,
            strict: false,
        };
        let r1 = rt.block_on(replay_recipe(&recipe, &opts)).unwrap();
        let r2 = rt.block_on(replay_recipe(&recipe, &opts)).unwrap();
        assert!(r1.ok);
        assert_eq!(r1.steps_executed, 5);
        assert!(r1.non_air_blocks > 2000);
        assert_eq!(
            r1.non_air_blocks, r2.non_air_blocks,
            "Replay must be 100% deterministic across runs"
        );
        assert_eq!(r1.parts_count, r2.parts_count);
    }
}
