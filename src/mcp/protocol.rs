use super::execute_tool_inner;
use super::manifest::tools_manifest;
use crate::server::AppState;
use crate::world::World;
use serde_json::{Value, json};
use std::fs;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::UNIX_EPOCH;

/// Optional multi-agent spatial region lock verification for any edit tool carrying `agent_id`.
pub(super) fn check_agent_region_for_args(w: &World, args: &Value) -> Result<(), String> {
    let agent = match args.get("agent_id").and_then(|v| v.as_str()) {
        Some(a) if !a.trim().is_empty() => a.trim(),
        _ => return Ok(()),
    };
    if w.region_locks.is_empty() {
        return Ok(());
    }
    // Extract approximate XZ edit bounding box from common arguments
    let bounds_opt: Option<(i32, i32, i32, i32)> =
        if let Some(b) = args.get("bounds").and_then(|v| v.as_array()) {
            if b.len() == 6 {
                Some((
                    b[0].as_i64().unwrap_or(0) as i32,
                    b[3].as_i64().unwrap_or(0) as i32,
                    b[2].as_i64().unwrap_or(0) as i32,
                    b[5].as_i64().unwrap_or(0) as i32,
                ))
            } else {
                None
            }
        } else if args.get("x0").is_some() && args.get("x1").is_some() {
            let x0 = args["x0"].as_i64().unwrap_or(0) as i32;
            let x1 = args["x1"].as_i64().unwrap_or(x0 as i64) as i32;
            let z0 = args["z0"].as_i64().unwrap_or(0) as i32;
            let z1 = args["z1"].as_i64().unwrap_or(z0 as i64) as i32;
            Some((x0, x1, z0, z1))
        } else if args.get("cx").is_some() && args.get("cz").is_some() {
            let cx = args["cx"].as_f64().unwrap_or(0.0) as i32;
            let cz = args["cz"].as_f64().unwrap_or(0.0) as i32;
            let rx = args
                .get("rx")
                .or_else(|| args.get("radius"))
                .or_else(|| args.get("w"))
                .and_then(|v| v.as_f64())
                .unwrap_or(16.0) as i32;
            let rz = args
                .get("rz")
                .or_else(|| args.get("radius"))
                .or_else(|| args.get("d"))
                .and_then(|v| v.as_f64())
                .unwrap_or(rx as f64) as i32;
            Some((cx - rx, cx + rx, cz - rz, cz + rz))
        } else if let Some(pts) = args.get("points").and_then(|v| v.as_array()) {
            let mut x0 = i32::MAX;
            let mut x1 = i32::MIN;
            let mut z0 = i32::MAX;
            let mut z1 = i32::MIN;
            for p in pts {
                if let Some(a) = p.as_array()
                    && a.len() >= 3
                {
                    let x = a[0].as_f64().unwrap_or(0.0) as i32;
                    let z = a[2].as_f64().unwrap_or(0.0) as i32;
                    x0 = x0.min(x);
                    x1 = x1.max(x);
                    z0 = z0.min(z);
                    z1 = z1.max(z);
                }
            }
            if x0 <= x1 {
                Some((x0, x1, z0, z1))
            } else {
                None
            }
        } else if let Some(blks) = args.get("blocks").and_then(|v| v.as_array()) {
            let mut x0 = i32::MAX;
            let mut x1 = i32::MIN;
            let mut z0 = i32::MAX;
            let mut z1 = i32::MIN;
            for b in blks {
                let x = b.get("x").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
                let z = b.get("z").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
                x0 = x0.min(x);
                x1 = x1.max(x);
                z0 = z0.min(z);
                z1 = z1.max(z);
            }
            if x0 <= x1 {
                Some((x0, x1, z0, z1))
            } else {
                None
            }
        } else if let Some(layers) = args.get("layers").and_then(|v| v.as_array()) {
            let (ox, oz) = if let Some(arr) = args.get("origin").and_then(|v| v.as_array()) {
                (
                    arr.first().and_then(|v| v.as_i64()).unwrap_or(0) as i32,
                    arr.get(2).and_then(|v| v.as_i64()).unwrap_or(0) as i32,
                )
            } else {
                (
                    args.get("ox").and_then(|v| v.as_i64()).unwrap_or(0) as i32,
                    args.get("oz").and_then(|v| v.as_i64()).unwrap_or(0) as i32,
                )
            };
            let plane = args
                .get("plane")
                .and_then(|v| v.as_str())
                .unwrap_or("xz")
                .trim()
                .to_ascii_lowercase();
            let mut x0 = ox;
            let mut x1 = ox;
            let mut z0 = oz;
            let mut z1 = oz;
            for (li, layer) in layers.iter().enumerate() {
                let rows_opt = layer
                    .as_array()
                    .or_else(|| layer.get("rows").and_then(|v| v.as_array()));
                let mut max_cols = 0i32;
                let mut n_rows = 0i32;
                if let Some(rows) = rows_opt {
                    n_rows = (rows.len() as i32 - 1).max(0);
                    for r in rows {
                        if let Some(s) = r.as_str() {
                            let w_chars = s.chars().filter(|c| !c.is_whitespace()).count() as i32;
                            max_cols = max_cols.max((w_chars - 1).max(0));
                        }
                    }
                }
                match plane.as_str() {
                    "xy" => {
                        let wz = layer
                            .get("z")
                            .and_then(|v| v.as_i64())
                            .map(|v| v as i32)
                            .or_else(|| {
                                layer
                                    .get("dz")
                                    .or_else(|| layer.get("d"))
                                    .and_then(|v| v.as_i64())
                                    .map(|v| oz + v as i32)
                            })
                            .unwrap_or(oz + li as i32);
                        x1 = x1.max(ox + max_cols);
                        z0 = z0.min(wz);
                        z1 = z1.max(wz);
                    }
                    "zy" | "yz" => {
                        let wx = layer
                            .get("x")
                            .and_then(|v| v.as_i64())
                            .map(|v| v as i32)
                            .or_else(|| {
                                layer
                                    .get("dx")
                                    .or_else(|| layer.get("d"))
                                    .and_then(|v| v.as_i64())
                                    .map(|v| ox + v as i32)
                            })
                            .unwrap_or(ox + li as i32);
                        x0 = x0.min(wx);
                        x1 = x1.max(wx);
                        z1 = z1.max(oz + max_cols);
                    }
                    _ => {
                        x1 = x1.max(ox + max_cols);
                        z1 = z1.max(oz + n_rows);
                    }
                }
            }
            Some((x0, x1, z0, z1))
        } else if let Some(ents) = args.get("entries").and_then(|v| v.as_array()) {
            let mut x0 = i32::MAX;
            let mut x1 = i32::MIN;
            let mut z0 = i32::MAX;
            let mut z1 = i32::MIN;
            for e in ents {
                if let (Some(x), Some(z)) = (
                    e.get("x").and_then(|v| v.as_i64()),
                    e.get("z").and_then(|v| v.as_i64()),
                ) {
                    x0 = x0.min(x as i32);
                    x1 = x1.max(x as i32);
                    z0 = z0.min(z as i32);
                    z1 = z1.max(z as i32);
                }
            }
            if x0 <= x1 {
                Some((x0, x1, z0, z1))
            } else {
                None
            }
        } else if let (Some(x), Some(z)) = (
            args.get("x").and_then(|v| v.as_i64()),
            args.get("z").and_then(|v| v.as_i64()),
        ) {
            Some((x as i32, x as i32, z as i32, z as i32))
        } else {
            None
        };

    if let Some((x0, x1, z0, z1)) = bounds_opt
        && let Some(err) = w.check_region_conflict(Some(agent), x0, x1, z0, z1)
    {
        return Err(err);
    }
    Ok(())
}

/// Negotiate the MCP protocol version cleanly across 2024-11-05 (legacy SSE / Claude Desktop / Cline / Cherry Studio),
/// 2025-03-26 (Streamable HTTP), 2025-06-18, and 2025-11-25 clients!
pub fn negotiate_protocol_version(requested: Option<&str>) -> &'static str {
    match requested.unwrap_or("").trim() {
        "2024-11-05" => "2024-11-05",
        "2025-03-26" => "2025-03-26",
        "2025-06-18" => "2025-06-18",
        "2025-11-25" => "2025-11-25",
        _ => "2025-03-26",
    }
}

/// Dynamic MCP capability-domain pruning filter (`?domains=world,build,camera,export&exclude=display,mods`).
/// Lets flagship models trim irrelevant tool schemas to reduce context token consumption
/// WITHOUT enabling Weak-Mode export hard gates (`McpProfile` stays `Full`!).
#[derive(Debug, Clone, Default)]
pub struct McpDomainFilter {
    pub include_domains: Vec<String>,
    pub exclude_domains: Vec<String>,
}

impl McpDomainFilter {
    fn normalize_domain_token(raw: &str) -> String {
        match raw.trim().to_ascii_lowercase().as_str() {
            "inspect" | "audits" => "audit".to_string(),
            "vision" | "render" | "cameras" => "camera".to_string(),
            "palette" | "blocks" | "mod" => "mods".to_string(),
            "regions" | "annotations" | "region" | "annotation" => "collab".to_string(),
            "templates" | "library" => "template".to_string(),
            "displays" | "display_entities" => "display".to_string(),
            "exports" => "export".to_string(),
            "worlds" => "world".to_string(),
            other => other.to_string(),
        }
    }

    pub fn from_query(domains: Option<&str>, exclude: Option<&str>) -> Self {
        let parse_list = |opt: Option<&str>| -> Vec<String> {
            opt.map(|s| {
                s.split(',')
                    .map(Self::normalize_domain_token)
                    .filter(|t| !t.is_empty())
                    .collect()
            })
            .unwrap_or_default()
        };
        Self {
            include_domains: parse_list(domains),
            exclude_domains: parse_list(exclude),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.include_domains.is_empty() && self.exclude_domains.is_empty()
    }

    /// Map any canonical `ouranix_*` tool name to its capability domains.
    pub fn tool_domains(tool_name: &str) -> &'static [&'static str] {
        match tool_name {
            "ouranix_list_worlds"
            | "ouranix_world_info"
            | "ouranix_new_world"
            | "ouranix_save_world"
            | "ouranix_load_world"
            | "ouranix_delete_world"
            | "ouranix_set_mc_version"
            | "ouranix_import_world"
            | "ouranix_undo"
            | "ouranix_redo" => &["world"],
            "ouranix_sculpt_terrain"
            | "ouranix_erode_terrain"
            | "ouranix_terrain_brush"
            | "ouranix_set_biome"
            | "ouranix_sky_island"
            | "ouranix_scatter_forest" => &["terrain"],
            "ouranix_query_surface" | "ouranix_survey_map" => &["terrain", "audit"],
            "ouranix_fill_box"
            | "ouranix_set_blocks"
            | "ouranix_build_structure"
            | "ouranix_build_blueprint"
            | "ouranix_replace_blocks"
            | "ouranix_build_rotated"
            | "ouranix_set_block_entity"
            | "ouranix_build_mapart"
            | "ouranix_apply_voxel_bin" => &["build"],
            "ouranix_resolve_world" => &["build", "audit"],
            "ouranix_sculpt_curve" | "ouranix_eval_sculpt" => &["sculpt", "build"],
            "ouranix_template" => &["template"],
            "ouranix_inspect_region" => &["audit"],
            "ouranix_capture_camera" | "ouranix_focus_viewport" => &["camera"],
            "ouranix_export_schem"
            | "ouranix_export_litematic"
            | "ouranix_export_schematic"
            | "ouranix_export_world" => &["export"],
            "ouranix_import_mod" | "ouranix_list_mods" | "ouranix_list_mod_blocks" => &["mods"],
            "ouranix_spawn_display_entities"
            | "ouranix_list_display_entities"
            | "ouranix_clear_display_entities" => &["display"],
            "ouranix_claim_region"
            | "ouranix_release_region"
            | "ouranix_list_regions"
            | "ouranix_get_annotations"
            | "ouranix_resolve_annotation" => &["collab"],
            _ => &["misc"],
        }
    }

    pub fn allows_tool(&self, tool_name: &str) -> bool {
        let doms = Self::tool_domains(tool_name);
        let name_lc = tool_name.to_ascii_lowercase();
        let short_lc = name_lc.strip_prefix("ouranix_").unwrap_or(&name_lc);

        if !self.include_domains.is_empty() {
            let matched = self
                .include_domains
                .iter()
                .any(|inc| doms.contains(&inc.as_str()) || inc == &name_lc || inc == short_lc);
            if !matched {
                return false;
            }
        }
        if !self.exclude_domains.is_empty() {
            let excluded = self
                .exclude_domains
                .iter()
                .any(|exc| doms.contains(&exc.as_str()) || exc == &name_lc || exc == short_lc);
            if excluded {
                return false;
            }
        }
        true
    }

    pub fn filter_manifest(&self, manifest: Value) -> Value {
        if self.is_empty() {
            return manifest;
        }
        match manifest {
            Value::Array(items) => Value::Array(
                items
                    .into_iter()
                    .filter(|item| {
                        let name = item.get("name").and_then(|v| v.as_str()).unwrap_or("");
                        self.allows_tool(name)
                    })
                    .collect(),
            ),
            other => other,
        }
    }
}

/// Handle either a single JSON-RPC 2.0 request/notification OR a JSON-RPC 2.0 batch array `[req1, req2, ...]`.
pub async fn handle_mcp_payload(
    state: Arc<AppState>,
    payload: Value,
    query_world: Option<&str>,
) -> Option<Value> {
    handle_mcp_payload_with_options(
        state,
        payload,
        query_world,
        crate::weak_mode::McpProfile::Full,
        &McpDomainFilter::default(),
    )
    .await
}

pub async fn handle_mcp_payload_with_profile(
    state: Arc<AppState>,
    payload: Value,
    query_world: Option<&str>,
    profile: crate::weak_mode::McpProfile,
) -> Option<Value> {
    handle_mcp_payload_with_options(
        state,
        payload,
        query_world,
        profile,
        &McpDomainFilter::default(),
    )
    .await
}

pub async fn handle_mcp_payload_with_options(
    state: Arc<AppState>,
    payload: Value,
    query_world: Option<&str>,
    profile: crate::weak_mode::McpProfile,
    domain_filter: &McpDomainFilter,
) -> Option<Value> {
    if let Value::Array(items) = payload {
        if items.is_empty() {
            return Some(json!({
                "jsonrpc": "2.0",
                "id": Value::Null,
                "error": { "code": -32600, "message": "Invalid Request: empty JSON-RPC batch" }
            }));
        }
        let mut responses = Vec::new();
        for item in items {
            if let Some(r) = handle_mcp_jsonrpc_with_options(
                state.clone(),
                item,
                query_world,
                profile,
                domain_filter,
            )
            .await
            {
                responses.push(r);
            }
        }
        if responses.is_empty() {
            None
        } else {
            Some(Value::Array(responses))
        }
    } else {
        handle_mcp_jsonrpc_with_options(state, payload, query_world, profile, domain_filter).await
    }
}

pub async fn handle_mcp_jsonrpc_with_profile(
    state: Arc<AppState>,
    req: Value,
    query_world: Option<&str>,
    profile: crate::weak_mode::McpProfile,
) -> Option<Value> {
    handle_mcp_jsonrpc_with_options(
        state,
        req,
        query_world,
        profile,
        &McpDomainFilter::default(),
    )
    .await
}

pub async fn handle_mcp_jsonrpc_with_options(
    state: Arc<AppState>,
    req: Value,
    query_world: Option<&str>,
    profile: crate::weak_mode::McpProfile,
    domain_filter: &McpDomainFilter,
) -> Option<Value> {
    let id = req.get("id").cloned();
    let method = req.get("method").and_then(|m| m.as_str()).unwrap_or("");

    // JSON-RPC 2.0 notifications (no id, or notifications/* / $/cancelRequest) never receive a response body!
    if id.is_none() || method.starts_with("notifications/") || method == "$/cancelRequest" {
        return None;
    }

    let is_weak = profile == crate::weak_mode::McpProfile::Weak;
    let result = match method {
        "initialize" => {
            let req_ver = req
                .get("params")
                .and_then(|p| p.get("protocolVersion"))
                .and_then(|v| v.as_str());
            let negotiated = negotiate_protocol_version(req_ver);
            let instr: &str = if is_weak {
                crate::weak_mode::weak_server_instructions()
            } else {
                concat!(
                    "Ouranix v",
                    env!("CARGO_PKG_VERSION"),
                    " (Windows/Linux/macOS): Rust Minecraft Java voxel engine synced to Studio (http://127.0.0.1:7860), 49 MCP tools (use `?domains=world,build,camera,export` to prune schemas; `?profile=weak` for 14-tool guided mode). ",
                    "Targets MC 1.20.1/1.21.1/1.21.11/26.3 and exports `.litematic` (v6/v7), `.schem`, `.schematic`, `.mca` (incl. in-place `patch_world_dir`), `.glb`, and HTML blueprints. ",
                    "Offline renderer (`ouranix_capture_camera`): GPU wgpu + CPU fallback (`vanilla`/`standard`/`cinematic`), posters, orbit/timelapse MP4. ",
                    "Strictly opt-in only (never use unless explicitly requested): Display Entities (`ouranix_spawn_display_entities`), Custom Player Heads (`ouranix_set_block_entity`), and AI-painted Resource Packs (`ouranix_import_mod`)."
                )
            };
            Ok(json!({
                "protocolVersion": negotiated,
                "capabilities": {
                    "tools": { "listChanged": false },
                    "resources": { "subscribe": false, "listChanged": false },
                    "prompts": { "listChanged": false },
                    "logging": {}
                },
                "serverInfo": {
                    "name": "ouranix",
                    "version": env!("CARGO_PKG_VERSION"),
                    "profile": profile.as_str(),
                    "domains_filter": {
                        "include": domain_filter.include_domains,
                        "exclude": domain_filter.exclude_domains
                    }
                },
                "instructions": instr
            }))
        }
        "ping" => Ok(json!({})),
        "tools/list" => {
            let base = if is_weak {
                crate::weak_mode::weak_tools_manifest()
            } else {
                tools_manifest()
            };
            Ok(json!({ "tools": domain_filter.filter_manifest(base) }))
        }
        "resources/list" => Ok(json!({ "resources": [] })),
        "resources/templates/list" => Ok(json!({ "resourceTemplates": [] })),
        "prompts/list" => Ok(json!({ "prompts": [] })),
        "logging/setLevel" => Ok(json!({})),
        "completion/complete" => Ok(json!({ "completion": { "values": [], "hasMore": false } })),
        "tools/call" => {
            let params = req.get("params").cloned().unwrap_or(json!({}));
            let tool = params.get("name").and_then(|s| s.as_str()).unwrap_or("");
            let args = params.get("arguments").cloned().unwrap_or(json!({}));
            execute_tool_with_profile(state, tool, &args, query_world, profile).await
        }
        _ => Err(format!("Unknown MCP method: {}", method)),
    };

    let is_tool_call = method == "tools/call";
    let resp = match result {
        Ok(res) => json!({ "jsonrpc": "2.0", "id": id.unwrap_or(Value::Null), "result": res }),
        Err(msg) if is_tool_call => {
            if msg.starts_with("Unknown Ouranix tool ") {
                json!({
                    "jsonrpc": "2.0",
                    "id": id.unwrap_or(Value::Null),
                    "error": { "code": -32602, "message": msg }
                })
            } else {
                // MCP specification: tool validation & execution errors return result.isError = true.
                json!({
                    "jsonrpc": "2.0",
                    "id": id.unwrap_or(Value::Null),
                    "result": {
                        "isError": true,
                        "content": [{ "type": "text", "text": msg }]
                    }
                })
            }
        }
        Err(msg) => {
            json!({
                "jsonrpc": "2.0",
                "id": id.unwrap_or(Value::Null),
                "error": { "code": -32601, "message": msg }
            })
        }
    };
    Some(resp)
}

#[derive(Clone)]
struct CaptureDedupState {
    world_uid: u64,
    revision: u64,
    atlas_ptr: usize,
    atlas_px: u32,
    last_access: u64,
    entries: Vec<(String, Option<String>)>,
}

const MAX_CAPTURE_DEDUP_WORLDS: usize = 64;

/// Per-`AppState` bounded camera-capture deduplication cache (zero process-global mutable singletons).
#[derive(Default)]
pub struct CaptureDedupCache {
    inner: parking_lot::Mutex<std::collections::HashMap<String, CaptureDedupState>>,
    clock: AtomicU64,
}

impl CaptureDedupCache {
    pub fn new() -> Self {
        Self {
            inner: parking_lot::Mutex::new(std::collections::HashMap::new()),
            clock: AtomicU64::new(1),
        }
    }

    pub fn clear_world(&self, world_id: &str) {
        self.inner.lock().remove(world_id);
    }

    pub fn world_count(&self) -> usize {
        self.inner.lock().len()
    }

    fn evict_if_needed(
        guard: &mut std::collections::HashMap<String, CaptureDedupState>,
        keep_id: &str,
    ) {
        while guard.len() > MAX_CAPTURE_DEDUP_WORLDS {
            let oldest = guard
                .iter()
                .filter(|(k, _)| k.as_str() != keep_id)
                .min_by_key(|(_, v)| v.last_access)
                .map(|(k, _)| k.clone());
            match oldest {
                Some(k) => {
                    guard.remove(&k);
                }
                None => break,
            }
        }
    }
}

fn is_dedup_eligible_preset(preset: &str) -> bool {
    matches!(
        preset.trim().to_ascii_lowercase().as_str(),
        "" | "auto"
            | "auto_opposite"
            | "top"
            | "turnaround"
            | "closeups"
            | "ortho_elevations"
            | "multiscale"
            | "interior_rooms"
            | "underside"
            | "multiview_diff"
    )
}

fn canonicalize_json(v: &Value) -> Value {
    match v {
        Value::Object(map) => {
            let mut sorted = std::collections::BTreeMap::new();
            for (k, val) in map {
                sorted.insert(k.clone(), canonicalize_json(val));
            }
            let mut out = serde_json::Map::new();
            for (k, val) in sorted {
                out.insert(k, val);
            }
            Value::Object(out)
        }
        Value::Array(arr) => Value::Array(arr.iter().map(canonicalize_json).collect()),
        _ => v.clone(),
    }
}

fn capture_args_signature(args: &Value) -> String {
    let mut cleaned = match args {
        Value::Object(m) => {
            let mut m2 = m.clone();
            m2.remove("label");
            m2.remove("force_render");
            Value::Object(m2)
        }
        _ => args.clone(),
    };
    if let Some(cmp) = args
        .get("compare_image")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        && let Ok(md) = fs::metadata(cmp)
        && let Ok(mt) = md.modified()
        && let Ok(dur) = mt.duration_since(UNIX_EPOCH)
        && let Some(obj) = cleaned.as_object_mut()
    {
        obj.insert(
            "__compare_mtime_ns".to_string(),
            json!(dur.as_nanos().to_string()),
        );
    }
    serde_json::to_string(&canonicalize_json(&cleaned)).unwrap_or_default()
}

fn check_capture_dedup(
    state: &AppState,
    arg_world: Option<&str>,
    args: &Value,
) -> Option<(String, u64, Option<String>)> {
    if args
        .get("force_render")
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
    {
        return None;
    }
    let preset = args.get("preset").and_then(|v| v.as_str()).unwrap_or("");
    if !is_dedup_eligible_preset(preset) {
        return None;
    }
    let wf = state.workflows.get_or_create(arg_world, None);
    let (uid, rev, atlas_ptr, atlas_px) = {
        let w = wf.world.read();
        (
            w.uid,
            w.revision,
            Arc::as_ptr(&w.palette.atlas_rgba) as usize,
            w.palette.atlas_px,
        )
    };
    let sig = capture_args_signature(args);
    let guard = state.capture_dedup.inner.lock();
    let st = guard.get(&wf.id)?;
    if st.world_uid == uid
        && st.revision == rev
        && st.atlas_ptr == atlas_ptr
        && st.atlas_px == atlas_px
        && let Some((_, saved)) = st.entries.iter().find(|(k, _)| k == &sig)
    {
        return Some((wf.id.clone(), rev, saved.clone()));
    }
    None
}

fn record_capture_dedup(state: &AppState, arg_world: Option<&str>, args: &Value, res: &Value) {
    let preset = args.get("preset").and_then(|v| v.as_str()).unwrap_or("");
    if !is_dedup_eligible_preset(preset) {
        return;
    }
    let has_image = res
        .get("content")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .any(|item| item.get("type").and_then(|t| t.as_str()) == Some("image"))
        })
        .unwrap_or(false);
    if !has_image {
        return;
    }
    let saved_path = res
        .get("content")
        .and_then(|v| v.as_array())
        .and_then(|arr| {
            arr.iter().find_map(|item| {
                if item.get("type").and_then(|t| t.as_str()) == Some("text") {
                    item.get("text")
                        .and_then(|t| t.as_str())
                        .and_then(|txt| serde_json::from_str::<Value>(txt).ok())
                        .and_then(|j| {
                            j.get("saved_path")
                                .and_then(|p| p.as_str())
                                .map(|s| s.to_string())
                        })
                } else {
                    None
                }
            })
        });
    let wf = state.workflows.get_or_create(arg_world, None);
    let (uid, rev, atlas_ptr, atlas_px) = {
        let w = wf.world.read();
        (
            w.uid,
            w.revision,
            Arc::as_ptr(&w.palette.atlas_rgba) as usize,
            w.palette.atlas_px,
        )
    };
    let sig = capture_args_signature(args);
    let mut guard = state.capture_dedup.inner.lock();
    let tick = state.capture_dedup.clock.fetch_add(1, Ordering::Relaxed);
    if !guard.contains_key(&wf.id) {
        CaptureDedupCache::evict_if_needed(&mut guard, &wf.id);
    }
    {
        let entry = guard
            .entry(wf.id.clone())
            .or_insert_with(|| CaptureDedupState {
                world_uid: uid,
                revision: rev,
                atlas_ptr,
                atlas_px,
                last_access: tick,
                entries: Vec::new(),
            });
        entry.last_access = tick;
        if entry.world_uid != uid
            || entry.revision != rev
            || entry.atlas_ptr != atlas_ptr
            || entry.atlas_px != atlas_px
        {
            entry.world_uid = uid;
            entry.revision = rev;
            entry.atlas_ptr = atlas_ptr;
            entry.atlas_px = atlas_px;
            entry.entries.clear();
        }
        entry.entries.retain(|(k, _)| k != &sig);
        if entry.entries.len() >= 8 {
            entry.entries.remove(0);
        }
        entry.entries.push((sig, saved_path));
    }
    CaptureDedupCache::evict_if_needed(&mut guard, &wf.id);
}

fn edit_distance(a: &str, b: &str) -> usize {
    let ab: Vec<char> = a.chars().collect();
    let bb: Vec<char> = b.chars().collect();
    let (m, n) = (ab.len(), bb.len());
    let mut prev: Vec<usize> = (0..=n).collect();
    let mut curr = vec![0usize; n + 1];
    for i in 1..=m {
        curr[0] = i;
        for j in 1..=n {
            let cost = if ab[i - 1] == bb[j - 1] { 0 } else { 1 };
            curr[j] = (prev[j] + 1).min(curr[j - 1] + 1).min(prev[j - 1] + cost);
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    prev[n]
}

pub(super) fn suggest_similar_tools(raw_tool: &str) -> String {
    let q = raw_tool.trim().to_ascii_lowercase();
    let alias_hint: Option<&str> = match q.as_str() {
        "fill_box" | "box" | "edit_box" | "ouranix_edit_box" => Some("`ouranix_fill_box`"),
        "set_blocks" | "place_blocks" | "set_block" => Some("`ouranix_set_blocks`"),
        "replace_blocks" | "replace" | "weather" => Some("`ouranix_replace_blocks`"),
        "build_tree" | "tree" | "custom_tree" | "ouranix_build_tree" | "ouranix_tree" => Some(
            "`ouranix_build_structure` with `kind='tree'` (and `species='bonsai_pine'|'willow'|'cherry'|'maple'|'ginkgo'|...`)",
        ),
        "waterfall" | "garden_rock" | "garden_path" | "garden_bridge" | "interior_structure"
        | "east_asian_roof" => Some("`ouranix_build_structure` (pass that name in `kind`)"),
        "capture_camera"
        | "render"
        | "render_view"
        | "screenshot"
        | "camera"
        | "ouranix_render_view" => Some("`ouranix_capture_camera`"),
        "audit" | "audit_enclosure" | "audit_floating" | "audit_interior" | "inspect"
        | "inspect_region" => Some("`ouranix_inspect_region`"),
        "export" | "export_world" | "export_litematic" | "litematic" => {
            Some("`ouranix_export_world`")
        }
        "undo" => Some("`ouranix_undo`"),
        "redo" => Some("`ouranix_redo`"),
        "terrain" | "sculpt_terrain" => Some("`ouranix_sculpt_terrain`"),
        "resolve" | "resolve_world" | "auto_seal" => Some("`ouranix_resolve_world`"),
        _ => None,
    };
    if let Some(h) = alias_hint {
        return format!(
            "Unknown Ouranix tool '{}'. Did you mean {}? Call `tools/list` for all 49 tools.",
            raw_tool, h
        );
    }
    let manifest = tools_manifest();
    let mut scored: Vec<(f64, String)> = manifest
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|t| t.get("name").and_then(|v| v.as_str()))
                .map(|name| {
                    let nl = name.to_ascii_lowercase();
                    let stripped = nl.strip_prefix("ouranix_").unwrap_or(&nl);
                    let q_stripped = q.strip_prefix("ouranix_").unwrap_or(&q);
                    let d = edit_distance(q_stripped, stripped).min(edit_distance(&q, &nl)) as f64;
                    let max_len = q_stripped.len().max(stripped.len()).max(1) as f64;
                    let mut score = 1.0 - (d / max_len);
                    if stripped.contains(q_stripped) || q_stripped.contains(stripped) {
                        score += 0.35;
                    }
                    (score, name.to_string())
                })
                .collect()
        })
        .unwrap_or_default();
    scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    let top: Vec<String> = scored
        .into_iter()
        .take(3)
        .filter(|(s, _)| *s > 0.25)
        .map(|(_, n)| format!("`{}`", n))
        .collect();
    if top.is_empty() {
        format!(
            "Unknown Ouranix tool '{}'. Call `tools/list` to inspect all 49 valid tool names.",
            raw_tool
        )
    } else {
        format!(
            "Unknown Ouranix tool '{}'. Did you mean: {}? Call `tools/list` for all 49 tools.",
            raw_tool,
            top.join(", ")
        )
    }
}

/// Catch unambiguous silent parameter hallucinations BEFORE mutating or no-op'ing,
/// returning crisp, copy-pasteable `Example: {...}` self-healing hints!
fn validate_common_arg_pitfalls(tool: &str, args: &Value) -> Result<(), String> {
    let Some(obj) = args.as_object() else {
        return Err(format!(
            "Invalid arguments for '{}': expected a JSON object. Fix Hint: pass a JSON object matching the tool schema.",
            tool
        ));
    };
    match tool {
        "ouranix_fill_box" => {
            let missing_corners: Vec<&str> = ["x0", "y0", "z0", "x1", "y1", "z1"]
                .into_iter()
                .filter(|k| !obj.contains_key(*k))
                .collect();
            if !missing_corners.is_empty() {
                let bad_keys: Vec<&str> = [
                    "min", "max", "from", "to", "start", "end", "pos1", "pos2", "bounds",
                ]
                .into_iter()
                .filter(|k| obj.contains_key(*k))
                .collect();
                let extra = if bad_keys.is_empty() {
                    String::new()
                } else {
                    format!(" (unsupported coordinate keys: {:?})", bad_keys)
                };
                return Err(format!(
                    "Invalid args for 'ouranix_fill_box': missing required corner keys {:?}{}. Example: {{\"x0\": -6, \"y0\": 64, \"z0\": -6, \"x1\": 6, \"y1\": 70, \"z1\": 6, \"block\": \"stone_bricks\"}}",
                    missing_corners, extra
                ));
            }
            if !obj.contains_key("block") {
                let bad_blk: Vec<&str> = ["material", "block_id", "block_type", "id", "name"]
                    .into_iter()
                    .filter(|k| obj.contains_key(*k))
                    .collect();
                let extra = if bad_blk.is_empty() {
                    String::new()
                } else {
                    format!(" (use 'block' instead of {:?})", bad_blk)
                };
                return Err(format!(
                    "Invalid args for 'ouranix_fill_box': missing required 'block'{}. Example: {{\"x0\": 0, \"y0\": 64, \"z0\": 0, \"x1\": 4, \"y1\": 68, \"z1\": 4, \"block\": \"oak_planks\"}}",
                    extra
                ));
            }
        }
        "ouranix_set_blocks" => {
            if !obj.contains_key("blocks") && !obj.contains_key("layers") {
                let bad: Vec<&str> = ["voxels", "placements", "edits", "cells", "block"]
                    .into_iter()
                    .filter(|k| obj.contains_key(*k))
                    .collect();
                let extra = if bad.is_empty() {
                    String::new()
                } else {
                    format!(" (found unsupported keys {:?})", bad)
                };
                return Err(format!(
                    "Invalid args for 'ouranix_set_blocks': provide either 'blocks' or ASCII 'layers'{}. Example: {{\"blocks\": [{{\"x\": 0, \"y\": 64, \"z\": 0, \"block\": \"lantern\"}}]}}",
                    extra
                ));
            }
        }
        "ouranix_build_structure" => {
            if obj
                .get("kind")
                .and_then(|v| v.as_str())
                .map(|s| s.trim().is_empty())
                .unwrap_or(true)
            {
                let bad: Vec<&str> = ["type", "structure", "structure_type", "preset", "mode"]
                    .into_iter()
                    .filter(|k| obj.contains_key(*k))
                    .collect();
                let extra = if bad.is_empty() {
                    String::new()
                } else {
                    format!(" (use 'kind' instead of {:?})", bad)
                };
                return Err(format!(
                    "Invalid args for 'ouranix_build_structure': missing required 'kind'{}. Popular kinds: east_asian_roof, parametric_roof, interior_structure, tree, garden_rock, waterfall, garden_path, garden_bridge, morphogen_spec, site_grounding, cga_facade. Example: {{\"kind\": \"tree\", \"species\": \"bonsai_pine\", \"x\": 0, \"y\": 64, \"z\": 0}}",
                    extra
                ));
            }
        }
        "ouranix_build_blueprint" => {
            if !obj.contains_key("ops") {
                return Err(
                    "Invalid args for 'ouranix_build_blueprint': missing required 'ops' array. Example: {\"ops\": [{\"kind\": \"plinth\", \"cx\": 0, \"y\": 64, \"cz\": 0, \"rx\": 8, \"rz\": 8, \"h\": 2}]}"
                        .to_string(),
                );
            }
        }
        "ouranix_replace_blocks" => {
            let solve_only = obj
                .get("solve_palette_only")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let has_grad_mode =
                obj.contains_key("gradient_mode") || obj.contains_key("gradient_stops");
            let has_to = obj.contains_key("to") || obj.contains_key("to_palette");
            let has_bad = ["old", "new", "source", "target", "find", "replace"]
                .into_iter()
                .any(|k| obj.contains_key(k));
            if !solve_only && !has_grad_mode && !has_to && has_bad {
                return Err(
                    "Invalid args for 'ouranix_replace_blocks': use 'from' and 'to' (or 'to_palette') instead of old/new/source/target. Example: {\"bounds\": [-10, 64, -10, 10, 80, 10], \"from\": \"stone_bricks\", \"to_palette\": [\"stone_bricks\", \"mossy_stone_bricks\", \"cracked_stone_bricks\"]}"
                        .to_string(),
                );
            }
        }
        "ouranix_inspect_region" if !obj.contains_key("mode") => {
            let bad: Vec<&str> = ["action", "type", "audit", "kind"]
                .into_iter()
                .filter(|k| obj.contains_key(*k))
                .collect();
            if !bad.is_empty() {
                return Err(format!(
                    "Invalid args for 'ouranix_inspect_region': use 'mode' instead of {:?}. Valid modes: palette_stats, blocks, slice_2d, audit_floating, audit_micro, audit_interior, audit_enclosure, audit_chinese, audit_macro, audit_perception, text_audit, material_list. Example: {{\"mode\": \"audit_enclosure\"}}",
                    bad
                ));
            }
        }
        _ => {}
    }
    Ok(())
}

fn enrich_tool_error(tool: &str, err: String) -> String {
    if err.contains("Example:") || err.contains("Fix Hint:") || err.contains("Did you mean") {
        return err;
    }
    let manifest = tools_manifest();
    if let Some(arr) = manifest.as_array()
        && let Some(tdef) = arr
            .iter()
            .find(|t| t.get("name").and_then(|v| v.as_str()) == Some(tool))
    {
        let schema = tdef.get("inputSchema");
        let req: Vec<&str> = schema
            .and_then(|s| s.get("required"))
            .and_then(|r| r.as_array())
            .map(|a| a.iter().filter_map(|v| v.as_str()).collect())
            .unwrap_or_default();
        let props: Vec<&str> = schema
            .and_then(|s| s.get("properties"))
            .and_then(|p| p.as_object())
            .map(|m| m.keys().take(10).map(|s| s.as_str()).collect())
            .unwrap_or_default();
        if !req.is_empty() || !props.is_empty() {
            return format!(
                "{} | Fix Hint for '{}': required={:?}, key_params={:?}",
                err, tool, req, props
            );
        }
    }
    err
}

/// Normalize incoming MCP tool names: silently accepts legacy `ouranos_*` aliases as `ouranix_*`.
pub fn canonical_tool_name(tool: &str) -> std::borrow::Cow<'_, str> {
    if let Some(rest) = tool.strip_prefix("ouranos_") {
        std::borrow::Cow::Owned(format!("ouranix_{}", rest))
    } else {
        std::borrow::Cow::Borrowed(tool)
    }
}

pub async fn execute_tool_with_profile(
    state: Arc<AppState>,
    tool: &str,
    args: &Value,
    query_world: Option<&str>,
    profile: crate::weak_mode::McpProfile,
) -> Result<Value, String> {
    let t0 = std::time::Instant::now();
    let canon = canonical_tool_name(tool);
    let tool = canon.as_ref();
    let profile_str = match profile {
        crate::weak_mode::McpProfile::Full => "full",
        crate::weak_mode::McpProfile::Weak => "weak",
    };

    if profile == crate::weak_mode::McpProfile::Full {
        let res = execute_tool_core(state.clone(), tool, args, query_world).await;
        record_mcp_audit(
            &state,
            McpAuditCtx {
                tool,
                args,
                query_world,
                profile: profile_str,
                blocked_by_gate: false,
            },
            t0,
            &res,
        );
        return res;
    }

    // Weak-Model Guided Mode (`?profile=weak`):
    // 1. Auto-upgrade basic structure primitives (`hall_box`, `cyl_tower`, `courtyard_wall`, `roof_spire`)
    //    to `detail_level='high'`, default `inspect_region` to `audit_craft`, and enable resolve auto-sealing.
    let eff_args = crate::weak_mode::augment_weak_args(tool, args);
    let arg_world = eff_args
        .get("world_id")
        .and_then(|v| v.as_str())
        .or(query_world);

    // 2. Hard craft gate BEFORE `ouranix_export_world` (blocks flat grey boxes & floating caps!)
    if tool == "ouranix_export_world" {
        let wf = state.workflows.get_or_create(arg_world, None);
        let gate_res = {
            let w = wf.world.read();
            state.weak_ledger.enforce_export_gate(&w, &wf.id, &eff_args)
        };
        if let Err(blocked_resp) = gate_res {
            let ok_blocked = Ok(blocked_resp);
            record_mcp_audit(
                &state,
                McpAuditCtx {
                    tool,
                    args: &eff_args,
                    query_world,
                    profile: profile_str,
                    blocked_by_gate: true,
                },
                t0,
                &ok_blocked,
            );
            return ok_blocked;
        }
    }

    // 3. Execute standard tool cleanly through Ouranix core
    let mut res = match execute_tool_core(state.clone(), tool, &eff_args, query_world).await {
        Ok(v) => v,
        Err(e) => {
            let err_res: Result<Value, String> = Err(e);
            record_mcp_audit(
                &state,
                McpAuditCtx {
                    tool,
                    args: &eff_args,
                    query_world,
                    profile: profile_str,
                    blocked_by_gate: false,
                },
                t0,
                &err_res,
            );
            return err_res;
        }
    };

    // 4. Record 6-stage craft progress & piggyback compact `_weak_coach` with live `bounds` + next call!
    let wf = state.workflows.get_or_create(arg_world, None);
    {
        let w = wf.world.read();
        state
            .weak_ledger
            .record_progress(&w, &wf.id, tool, &eff_args, &res);
        if tool != "ouranix_list_worlds" && tool != "ouranix_delete_world" {
            state.weak_ledger.attach_coach(&w, &wf.id, tool, &mut res);
        }
    }
    let out = Ok(res);
    record_mcp_audit(
        &state,
        McpAuditCtx {
            tool,
            args: &eff_args,
            query_world,
            profile: profile_str,
            blocked_by_gate: false,
        },
        t0,
        &out,
    );
    out
}

pub async fn execute_tool(
    state: Arc<AppState>,
    tool: &str,
    args: &Value,
    query_world: Option<&str>,
) -> Result<Value, String> {
    let t0 = std::time::Instant::now();
    let canon = canonical_tool_name(tool);
    let tool = canon.as_ref();
    let res = execute_tool_core(state.clone(), tool, args, query_world).await;
    record_mcp_audit(
        &state,
        McpAuditCtx {
            tool,
            args,
            query_world,
            profile: "full",
            blocked_by_gate: false,
        },
        t0,
        &res,
    );
    res
}

struct McpAuditCtx<'a> {
    tool: &'a str,
    args: &'a Value,
    query_world: Option<&'a str>,
    profile: &'a str,
    blocked_by_gate: bool,
}

fn record_mcp_audit(
    state: &AppState,
    ctx: McpAuditCtx<'_>,
    t0: std::time::Instant,
    result: &Result<Value, String>,
) {
    let McpAuditCtx {
        tool,
        args,
        query_world,
        profile,
        blocked_by_gate,
    } = ctx;
    let actor = args
        .get("agent_id")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("mcp")
        .to_string();
    let world_id = args
        .get("world_id")
        .and_then(|v| v.as_str())
        .or(query_world)
        .map(|s| s.to_string());
    let (status, error) = if blocked_by_gate {
        (
            "blocked",
            Some("Blocked by weak-mode craft export gate".to_string()),
        )
    } else {
        match result {
            Ok(_) => ("ok", None),
            Err(e) => ("error", Some(crate::audit_log::truncate_audit_text(e, 240))),
        }
    };
    state.audit_log.record(crate::audit_log::AuditRecord {
        ts_unix_ms: crate::audit_log::now_unix_ms(),
        channel: "mcp",
        actor,
        world_id,
        op: tool.to_string(),
        profile: Some(profile.to_string()),
        status,
        duration_ms: t0.elapsed().as_millis() as u64,
        args_summary: crate::audit_log::summarize_args_redacted(args),
        error,
    });
}

async fn execute_tool_core(
    state: Arc<AppState>,
    tool: &str,
    args: &Value,
    query_world: Option<&str>,
) -> Result<Value, String> {
    validate_common_arg_pitfalls(tool, args)?;

    let arg_world = args
        .get("world_id")
        .and_then(|v| v.as_str())
        .or(query_world);
    if tool == "ouranix_capture_camera"
        && let Some((wid, rev, saved_path)) = check_capture_dedup(&state, arg_world, args)
    {
        return Ok(json!({
            "content": [{
                "type": "text",
                "text": serde_json::to_string_pretty(&json!({
                    "ok": true,
                    "world_id": wid,
                    "deduplicated": true,
                    "world_revision": rev,
                    "saved_path": saved_path,
                    "message": format!(
                        "World unchanged (revision {}) since an identical capture was already returned. Skipping redundant PNG to save vision tokens — edit the world first, change camera/preset, or pass `force_render: true` to force a fresh image.",
                        rev
                    )
                })).unwrap_or_default()
            }]
        }));
    }

    match execute_tool_inner(state.clone(), tool, args, query_world).await {
        Ok(res) => {
            if tool == "ouranix_capture_camera" {
                record_capture_dedup(&state, arg_world, args, &res);
            }
            Ok(res)
        }
        Err(err) => Err(enrich_tool_error(tool, err)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::make_test_app_state;
    use serde_json::json;

    #[tokio::test]
    async fn test_protocol_canonical_aliases_suggestions_and_pitfall_validation() {
        assert_eq!(canonical_tool_name("ouranos_fill_box"), "ouranix_fill_box");
        assert_eq!(canonical_tool_name("ouranix_fill_box"), "ouranix_fill_box");
        assert_eq!(negotiate_protocol_version(Some("2025-11-25")), "2025-11-25");
        assert_eq!(negotiate_protocol_version(Some("unknown")), "2025-03-26");

        let hint = suggest_similar_tools("build_tree");
        assert!(
            hint.contains("ouranix_build_structure"),
            "Expected helpful hint: {}",
            hint
        );

        let bad_fill = validate_common_arg_pitfalls("ouranix_fill_box", &json!({"x0": 0}));
        assert!(
            bad_fill.is_err(),
            "Incomplete fill_box must be caught early"
        );

        let (st, tmp) = make_test_app_state("mcp_protocol");
        let unknown = handle_mcp_payload_with_profile(
            st.clone(),
            json!({"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"ouranix_nonexistent_tool","arguments":{}}}),
            None,
            crate::weak_mode::McpProfile::Full,
        )
        .await
        .expect("JSON-RPC response expected");
        assert_eq!(
            unknown["error"]["code"],
            json!(-32602),
            "Unknown tool must return JSON-RPC -32602 Invalid params"
        );

        let unknown_method = handle_mcp_payload_with_profile(
            st.clone(),
            json!({"jsonrpc":"2.0","id":70,"method":"nonexistent/method","params":{}}),
            None,
            crate::weak_mode::McpProfile::Full,
        )
        .await
        .expect("JSON-RPC response expected");
        assert_eq!(
            unknown_method["error"]["code"],
            json!(-32601),
            "Unknown JSON-RPC method must return -32601"
        );

        let bad_dims = handle_mcp_payload_with_profile(
            st.clone(),
            json!({"jsonrpc":"2.0","id":71,"method":"tools/call","params":{"name":"ouranix_build_structure","arguments":{"kind":"hall_box","cx":0,"y":64,"cz":0,"w":-5,"h":8,"d":8}}}),
            None,
            crate::weak_mode::McpProfile::Full,
        )
        .await
        .expect("MCP tool error response expected");
        assert!(
            bad_dims.get("error").is_none(),
            "Tool execution error must use result.isError=true, not JSON-RPC error: {}",
            bad_dims
        );
        assert_eq!(
            bad_dims["result"]["isError"],
            json!(true),
            "Tool execution error must set isError=true: {}",
            bad_dims
        );

        let notif = handle_mcp_payload_with_profile(
            st.clone(),
            json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
            None,
            crate::weak_mode::McpProfile::Full,
        )
        .await;
        assert!(notif.is_none(), "JSON-RPC notifications must return None");

        // Dynamic MCP capability domain pruning (?domains=...&exclude=...) without Weak-Mode export blocks!
        let f_inc =
            McpDomainFilter::from_query(Some("build,camera,export"), Some("ouranix_build_mapart"));
        let list_pruned = handle_mcp_payload_with_options(
            st.clone(),
            json!({"jsonrpc":"2.0","id":8,"method":"tools/list","params":{}}),
            None,
            crate::weak_mode::McpProfile::Full,
            &f_inc,
        )
        .await
        .expect("pruned tools/list");
        let names: Vec<String> = list_pruned["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|t| t["name"].as_str().map(|s| s.to_string()))
            .collect();
        assert!(names.contains(&"ouranix_fill_box".to_string()));
        assert!(names.contains(&"ouranix_capture_camera".to_string()));
        assert!(names.contains(&"ouranix_export_litematic".to_string()));
        assert!(
            !names.contains(&"ouranix_build_mapart".to_string()),
            "Excluded tool must be removed"
        );
        assert!(
            !names.contains(&"ouranix_spawn_display_entities".to_string()),
            "Unselected domain must be pruned"
        );
        assert!(
            names.len() < 25,
            "Domain pruning must substantially shrink schema count, got {}",
            names.len()
        );

        let f_exc = McpDomainFilter::from_query(None, Some("display,mods"));
        let list_exc = handle_mcp_payload_with_options(
            st,
            json!({"jsonrpc":"2.0","id":9,"method":"tools/list","params":{}}),
            None,
            crate::weak_mode::McpProfile::Full,
            &f_exc,
        )
        .await
        .expect("exclude tools/list");
        let exc_names: Vec<String> = list_exc["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|t| t["name"].as_str().map(|s| s.to_string()))
            .collect();
        assert!(!exc_names.contains(&"ouranix_spawn_display_entities".to_string()));
        assert!(!exc_names.contains(&"ouranix_import_mod".to_string()));
        assert!(exc_names.contains(&"ouranix_export_world".to_string()));

        // Verify CaptureDedupCache LRU eviction stays bounded <= 64 worlds (scoped per AppState!)
        let dedup = CaptureDedupCache::new();
        {
            let mut guard = dedup.inner.lock();
            for i in 0..80u64 {
                let wid = format!("lru_cap_w_{}", i);
                CaptureDedupCache::evict_if_needed(&mut guard, &wid);
                guard.insert(
                    wid.clone(),
                    CaptureDedupState {
                        world_uid: i + 1,
                        revision: 1,
                        atlas_ptr: 0,
                        atlas_px: 16,
                        last_access: dedup.clock.fetch_add(1, Ordering::Relaxed),
                        entries: Vec::new(),
                    },
                );
                CaptureDedupCache::evict_if_needed(&mut guard, &wid);
            }
        }
        assert!(dedup.world_count() <= MAX_CAPTURE_DEDUP_WORLDS);
        dedup.clear_world("lru_cap_w_79");

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
