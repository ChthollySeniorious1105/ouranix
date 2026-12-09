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
            | "ouranix_sky_island"
            | "ouranix_scatter_forest" => &["terrain"],
            "ouranix_set_biome" => &["terrain", "paint"],
            "ouranix_query_surface" | "ouranix_survey_map" => &["terrain", "audit"],
            "ouranix_fill_box"
            | "ouranix_build_structure"
            | "ouranix_build_blueprint"
            | "ouranix_build_rotated"
            | "ouranix_apply_voxel_bin" => &["build"],
            "ouranix_set_blocks"
            | "ouranix_replace_blocks"
            | "ouranix_set_block_entity"
            | "ouranix_build_mapart" => &["build", "paint"],
            "ouranix_resolve_world" => &["build", "audit"],
            "ouranix_sculpt_curve" | "ouranix_eval_sculpt" => &["sculpt", "build"],
            "ouranix_template" => &["template"],
            "ouranix_inspect_region" => &["audit"],
            "ouranix_fix" => &["audit", "build"],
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
            "ouranix_design_choice" => &["build", "collab"],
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
    let is_progressive = profile == crate::weak_mode::McpProfile::Progressive;
    let result = match method {
        "initialize" => {
            let req_ver = req
                .get("params")
                .and_then(|p| p.get("protocolVersion"))
                .and_then(|v| v.as_str());
            let negotiated = negotiate_protocol_version(req_ver);
            let instr: &str = if is_weak {
                crate::weak_mode::weak_server_instructions()
            } else if is_progressive {
                crate::weak_mode::progressive_server_instructions()
            } else {
                concat!(
                    "Ouranix v",
                    env!("CARGO_PKG_VERSION"),
                    " (Windows/Linux/macOS): Rust Minecraft Java voxel engine synced to Studio (http://127.0.0.1:7860), 51 MCP tools (default `?profile=progressive`: 14 core + discovery; `?profile=full` for all 51; `?domains=...` to prune; `?profile=weak` for 14-tool guided mode; `compact: true` for minimal receipts). ",
                    "Default collaborative workflow (unless user asks for autonomous one-shot): use `ouranix_design_choice` (draft->ask->await, or chat fallback+answer if ws_clients=0) at key architectural trade-offs; rounds are user-paced. ",
                    "Exports `.litematic` (v6/v7), `.schem`, `.schematic`, `.mca`, `.glb`, HTML blueprints. Strictly opt-in only: Display Entities, Custom Player Heads, AI-painted Resource Packs."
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
                    "contract_version": super::CONTRACT_VERSION,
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
            } else if is_progressive {
                progressive_tools_manifest()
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
    let called_tool_name: String = if is_tool_call {
        let raw_name = req
            .get("params")
            .and_then(|p| p.get("name"))
            .and_then(|s| s.as_str())
            .unwrap_or("");
        canonical_tool_name(raw_name).into_owned()
    } else {
        String::new()
    };
    let resp = match result {
        Ok(res) => json!({ "jsonrpc": "2.0", "id": id.unwrap_or(Value::Null), "result": res }),
        Err(msg) if is_tool_call => {
            let structured = super::errors::classify_tool_error(&called_tool_name, &msg);
            if structured.code == "UNKNOWN_TOOL" {
                json!({
                    "jsonrpc": "2.0",
                    "id": id.unwrap_or(Value::Null),
                    "error": {
                        "code": -32602,
                        "message": structured.message,
                        "data": {
                            "code": structured.code,
                            "message": structured.message,
                            "fix": structured.fix,
                            "tool": called_tool_name
                        }
                    }
                })
            } else {
                // MCP specification: tool validation & execution errors return result.isError = true,
                // carrying structured `{ code, message, fix }` in both `result.error` and JSON `content[0].text`
                // so lightweight/weak models can read `code` and `fix` directly.
                let text_json = structured.to_mcp_text_json();
                json!({
                    "jsonrpc": "2.0",
                    "id": id.unwrap_or(Value::Null),
                    "result": {
                        "isError": true,
                        "error": structured.to_error_object(),
                        "content": [{ "type": "text", "text": text_json }]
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
        || args
            .get("include_audit")
            .and_then(|v| v.as_bool())
            .unwrap_or(false)
    {
        return None;
    }
    let preset = args.get("preset").and_then(|v| v.as_str()).unwrap_or("");
    let has_ref_image = args
        .get("reference_image")
        .and_then(|v| v.as_str())
        .is_some_and(|s| !s.trim().is_empty());
    if has_ref_image || !is_dedup_eligible_preset(preset) {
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
        "fix" | "auto_fix" | "repair" | "fix_defects" => Some("`ouranix_fix`"),
        _ => None,
    };
    if let Some(h) = alias_hint {
        return format!(
            "Unknown Ouranix tool '{}'. Did you mean {}? Call `tools/list` for all 51 tools.",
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
            "Unknown Ouranix tool '{}'. Call `tools/list` to inspect all 51 valid tool names.",
            raw_tool
        )
    } else {
        format!(
            "Unknown Ouranix tool '{}'. Did you mean: {}? Call `tools/list` for all 51 tools.",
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
    let profile_str = profile.as_str();
    let wants_compact = args
        .get("compact")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);

    // Progressive on-demand schema discovery meta-tool (available in `progressive` and `full`)
    if tool == "ouranix_discover_tools" {
        let mut res = execute_discover_tools(args);
        if let Ok(ref mut v) = res {
            if wants_compact {
                apply_compact_projection(tool, v);
            }
            super::registry::attach_structured_content(tool, v);
        }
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

    if profile != crate::weak_mode::McpProfile::Weak {
        let mut res = execute_tool_core(state.clone(), tool, args, query_world).await;
        if let Ok(ref mut v) = res {
            if wants_compact {
                apply_compact_projection(tool, v);
            }
            super::registry::attach_structured_content(tool, v);
        }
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

    // 2. Hard craft gate BEFORE ANY gated export tool (`export_world`, `export_litematic`, `export_schem`, `export_schematic`)
    if crate::weak_mode::is_gated_export_tool(tool) {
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
    let res_world_id = if matches!(tool, "ouranix_load_world" | "ouranix_new_world") {
        res.get("content")
            .and_then(|v| v.as_array())
            .and_then(|a| a.first())
            .and_then(|item| item.get("text"))
            .and_then(|v| v.as_str())
            .and_then(|txt| serde_json::from_str::<Value>(txt).ok())
            .and_then(|v| {
                v.get("world_id")
                    .and_then(|w| w.as_str())
                    .map(|s| s.to_string())
            })
    } else {
        None
    };
    let wf = state
        .workflows
        .get_or_create(res_world_id.as_deref().or(arg_world), None);
    {
        let w = wf.world.read();
        state
            .weak_ledger
            .record_progress(&w, &wf.id, tool, &eff_args, &res);
        if tool != "ouranix_list_worlds" && tool != "ouranix_delete_world" {
            state.weak_ledger.attach_coach(&w, &wf.id, tool, &mut res);
        }
    }
    if wants_compact {
        apply_compact_projection(tool, &mut res);
    }
    super::registry::attach_structured_content(tool, &mut res);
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
    let res = match res {
        Ok(mut v) => {
            if args
                .get("compact")
                .and_then(|c| c.as_bool())
                .unwrap_or(false)
            {
                apply_compact_projection(tool, &mut v);
            }
            super::registry::attach_structured_content(tool, &mut v);
            Ok(v)
        }
        Err(e) => Err(e),
    };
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

const PROGRESSIVE_CORE_TOOLS: &[&str] = &[
    "ouranix_world_info",
    "ouranix_new_world",
    "ouranix_sculpt_terrain",
    "ouranix_build_structure",
    "ouranix_set_blocks",
    "ouranix_replace_blocks",
    "ouranix_eval_sculpt",
    "ouranix_resolve_world",
    "ouranix_inspect_region",
    "ouranix_fix",
    "ouranix_design_choice",
    "ouranix_capture_camera",
    "ouranix_export_world",
    "ouranix_undo",
];

fn slim_tool_schema(tool_entry: &Value) -> Value {
    let name = tool_entry
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let raw_desc = tool_entry
        .get("description")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let short_desc: String = if name == "ouranix_build_structure" {
        "Parametric architecture & landscape compiler (33 kinds): hall_box, cyl_tower, plinth, colonnade, courtyard_wall, arch_bridge, staircase, roof_gable/hip/pagoda/dome/spire, parametric_roof, parametric_vault, east_asian_roof, chinese_column_grid, multi_wing_roof, site_grounding, macro_massing, cga_facade, urban_parcel_fabric, interior_structure, interior_staircase, tree, garden_rock, waterfall, garden_bridge, garden_path. Call ouranix_discover_tools(tool='ouranix_build_structure', kind='<kind>') for exact schema, enums & example.".to_string()
    } else if raw_desc.chars().count() > 180 {
        let mut s: String = raw_desc.chars().take(177).collect();
        s.push_str("...");
        s
    } else {
        raw_desc.to_string()
    };

    let mut slim_props = serde_json::Map::new();
    let required = tool_entry
        .get("inputSchema")
        .and_then(|s| s.get("required"))
        .cloned()
        .unwrap_or_else(|| json!([]));
    const BUILD_STRUCTURE_SLIM_KEYS: &[&str] = &[
        "world_id",
        "part_id",
        "kind",
        "cx",
        "y",
        "cz",
        "w",
        "h",
        "d",
        "r",
        "wall",
        "trim",
        "roof",
        "foundation",
        "op_id",
        "dry_run",
        "expected_revision",
    ];
    if let Some(props) = tool_entry
        .get("inputSchema")
        .and_then(|s| s.get("properties"))
        .and_then(|p| p.as_object())
    {
        for (k, v) in props {
            if name == "ouranix_build_structure" && !BUILD_STRUCTURE_SLIM_KEYS.contains(&k.as_str())
            {
                continue;
            }
            let mut p = serde_json::Map::new();
            if let Some(t) = v.get("type") {
                p.insert("type".to_string(), t.clone());
            }
            if let Some(en) = v.get("enum")
                && en.as_array().map(|a| a.len() <= 16).unwrap_or(false)
            {
                p.insert("enum".to_string(), en.clone());
            }
            if let Some(def) = v.get("default") {
                p.insert("default".to_string(), def.clone());
            }
            slim_props.insert(k.clone(), Value::Object(p));
        }
    }
    slim_props
        .entry("compact".to_string())
        .or_insert_with(|| json!({ "type": "boolean", "default": false }));
    let mut entry_out = json!({
        "name": name,
        "description": short_desc,
        "inputSchema": {
            "type": "object",
            "required": required,
            "properties": slim_props,
            "additionalProperties": true
        }
    });
    if let Some(obj) = entry_out.as_object_mut() {
        if let Some(ann) = tool_entry.get("annotations") {
            obj.insert("annotations".into(), ann.clone());
        }
        if let Some(os) = tool_entry.get("outputSchema") {
            obj.insert("outputSchema".into(), os.clone());
        }
    }
    entry_out
}

pub fn progressive_tools_count() -> usize {
    PROGRESSIVE_CORE_TOOLS.len() + 1
}

/// Curated `?profile=progressive` manifest: 14 high-frequency core tools (slimmed schemas)
/// + 1 `ouranix_discover_tools` meta-tool (15 tools total, <1/3 of full manifest).
pub fn progressive_tools_manifest() -> Value {
    let full = tools_manifest();
    let mut out: Vec<Value> = Vec::with_capacity(PROGRESSIVE_CORE_TOOLS.len() + 1);
    if let Some(arr) = full.as_array() {
        for &core_name in PROGRESSIVE_CORE_TOOLS {
            if let Some(entry) = arr
                .iter()
                .find(|t| t.get("name").and_then(|v| v.as_str()) == Some(core_name))
            {
                out.push(slim_tool_schema(entry));
            }
        }
    }
    let disc_ann = super::registry::lookup_tool_contract("ouranix_discover_tools")
        .map(|c| c.annotations.to_json())
        .unwrap_or(Value::Null);
    let disc_out = super::registry::output_schema_for_tool("ouranix_discover_tools")
        .unwrap_or_else(|| json!({ "type": "object" }));
    out.push(json!({
        "name": "ouranix_discover_tools",
        "description": "Progressive tool & sub-schema discovery: inspect a single kind/action/preset flat object schema + runnable example (<=2KB) via `(tool, kind|action|preset|mode)`, or expand full inputSchemas by `domain`, keyword `query`, or `tools` list. Call with no arguments to list all domains, 51 tools, and sub-schema selectors.",
        "annotations": disc_ann,
        "outputSchema": disc_out,
        "inputSchema": {
            "type": "object",
            "properties": {
                "tool": {
                    "type": "string",
                    "description": "Exact tool name for focused sub-schema lookup (e.g. `ouranix_build_structure`, `ouranix_template`, `ouranix_capture_camera`)."
                },
                "kind": {
                    "type": "string",
                    "description": "Structure kind for `ouranix_build_structure` / `ouranix_build_rotated` (returns flat object schema + runnable example <=2KB)."
                },
                "action": {
                    "type": "string",
                    "description": "Action selector for `ouranix_template` / `ouranix_design_choice` (returns flat object schema + runnable example <=2KB)."
                },
                "preset": {
                    "type": "string",
                    "description": "Preset selector for `ouranix_capture_camera` (returns flat object schema + runnable example <=2KB)."
                },
                "mode": {
                    "type": "string",
                    "description": "Mode selector for `ouranix_inspect_region` (returns flat object schema + runnable example <=2KB)."
                },
                "domain": {
                    "type": "string",
                    "description": "Single domain or comma-separated domains (e.g. `mods`, `terrain,paint`, `export`, `all`)"
                },
                "query": {
                    "type": "string",
                    "description": "Case-insensitive keyword matched against tool name and description"
                },
                "tools": {
                    "type": "array",
                    "items": { "type": "string" },
                    "description": "Exact tool name(s) whose full schema should be returned"
                },
                "compact_schema": {
                    "type": "boolean",
                    "default": false,
                    "description": "When true, return slimmed property schemas instead of full verbose descriptions"
                },
                "compact": {
                    "type": "boolean",
                    "default": false
                }
            }
        }
    }));
    Value::Array(out)
}

fn execute_discover_tools(args: &Value) -> Result<Value, String> {
    let full = tools_manifest();
    let arr = full.as_array().cloned().unwrap_or_default();

    // Focused single kind / action / preset / mode sub-schema lookup (<= 2KB flat object + runnable example!)
    let single_tool = args
        .get("tool")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let selector = args
        .get("kind")
        .or_else(|| args.get("action"))
        .or_else(|| args.get("preset"))
        .or_else(|| args.get("mode"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty());

    if let Some(sel) = selector {
        let inferred_tool = single_tool.unwrap_or_else(|| {
            if args.get("kind").is_some() {
                "ouranix_build_structure"
            } else if args.get("preset").is_some() {
                "ouranix_capture_camera"
            } else if args.get("mode").is_some() {
                "ouranix_inspect_region"
            } else {
                "ouranix_template"
            }
        });
        let payload = super::registry::discover_subschema(&full, inferred_tool, sel)?;
        return Ok(json!({
            "content": [{
                "type": "text",
                "text": serde_json::to_string(&payload).unwrap_or_default()
            }]
        }));
    }

    let domain_arg = args
        .get("domain")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let query_arg = args
        .get("query")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty());
    let mut exact_tools: Vec<String> = args
        .get("tools")
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str())
                .map(|s| canonical_tool_name(s.trim()).into_owned())
                .collect()
        })
        .unwrap_or_default();
    if let Some(t) = single_tool {
        exact_tools.push(canonical_tool_name(t).into_owned());
    }
    let compact_schema = args
        .get("compact_schema")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);

    if domain_arg.is_none() && query_arg.is_none() && exact_tools.is_empty() {
        let mut by_domain: std::collections::BTreeMap<String, Vec<String>> =
            std::collections::BTreeMap::new();
        for t in &arr {
            let name = t.get("name").and_then(|v| v.as_str()).unwrap_or("");
            for &dom in McpDomainFilter::tool_domains(name) {
                by_domain
                    .entry(dom.to_string())
                    .or_default()
                    .push(name.to_string());
            }
        }
        let payload = json!({
            "ok": true,
            "contract_version": super::CONTRACT_VERSION,
            "total_tools": arr.len(),
            "core_tools_loaded": PROGRESSIVE_CORE_TOOLS,
            "domains": by_domain,
            "subschemas": super::registry::subschema_index_summary(),
            "hint": "Call ouranix_discover_tools(tool='ouranix_build_structure', kind='east_asian_roof') for a compact <=2KB sub-schema + runnable example, or pass domain='mods' / query='roof'. All 51 tools are callable directly even before discovery."
        });
        return Ok(json!({
            "content": [{
                "type": "text",
                "text": serde_json::to_string_pretty(&payload).unwrap_or_default()
            }]
        }));
    }

    let wanted_domains: Vec<String> = domain_arg
        .map(|s| {
            s.split(',')
                .map(McpDomainFilter::normalize_domain_token)
                .filter(|t| !t.is_empty())
                .collect()
        })
        .unwrap_or_default();
    let want_all = wanted_domains.iter().any(|d| d == "all");

    let mut matched: Vec<Value> = Vec::new();
    for t in &arr {
        let name = t.get("name").and_then(|v| v.as_str()).unwrap_or("");
        let desc = t
            .get("description")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let doms = McpDomainFilter::tool_domains(name);

        let hit_exact = !exact_tools.is_empty() && exact_tools.iter().any(|e| e == name);
        let hit_domain = !wanted_domains.is_empty()
            && (want_all || wanted_domains.iter().any(|d| doms.contains(&d.as_str())));
        let hit_query = query_arg
            .as_ref()
            .is_some_and(|q| name.to_ascii_lowercase().contains(q) || desc.contains(q));

        if hit_exact || hit_domain || hit_query {
            matched.push(if compact_schema {
                slim_tool_schema(t)
            } else {
                t.clone()
            });
        }
    }

    let payload = json!({
        "ok": true,
        "contract_version": super::CONTRACT_VERSION,
        "matched_count": matched.len(),
        "total_tools": arr.len(),
        "tools": matched
    });
    Ok(json!({
        "content": [{
            "type": "text",
            "text": serde_json::to_string_pretty(&payload).unwrap_or_default()
        }]
    }))
}

fn compact_json_value(val: &Value, depth: usize) -> Value {
    const DROP_KEYS: &[&str] = &[
        "_hint",
        "hint",
        "tips",
        "guidance",
        "notes",
        "palette_names",
        "verbose_samples",
        "raw_blocks",
        "ascii_grid",
        "block_counts_all",
        "description_verbose",
    ];
    match val {
        Value::Object(map) => {
            let mut out = serde_json::Map::new();
            for (k, v) in map {
                if DROP_KEYS.contains(&k.as_str()) {
                    continue;
                }
                if v.is_null() {
                    continue;
                }
                if let Some(a) = v.as_array()
                    && a.is_empty()
                {
                    continue;
                }
                if let Some(o) = v.as_object()
                    && o.is_empty()
                {
                    continue;
                }
                let projected = if depth >= 4 {
                    v.clone()
                } else {
                    compact_json_value(v, depth + 1)
                };
                out.insert(k.clone(), projected);
            }
            Value::Object(out)
        }
        Value::Array(items) => {
            const MAX_ITEMS: usize = 6;
            if items.len() <= MAX_ITEMS {
                Value::Array(
                    items
                        .iter()
                        .map(|x| compact_json_value(x, depth + 1))
                        .collect(),
                )
            } else {
                let mut trimmed: Vec<Value> = items
                    .iter()
                    .take(MAX_ITEMS)
                    .map(|x| compact_json_value(x, depth + 1))
                    .collect();
                trimmed.push(json!({ "_truncated": true, "total": items.len() }));
                Value::Array(trimmed)
            }
        }
        Value::String(s) if s.chars().count() > 260 && depth > 0 => {
            let mut cut: String = s.chars().take(257).collect();
            cut.push_str("...");
            Value::String(cut)
        }
        other => other.clone(),
    }
}

/// Apply `compact: true` receipt projection to an MCP tool response in-place.
/// Preserves image blocks untouched and shrinks JSON text payloads for minimal context usage.
pub fn apply_compact_projection(tool: &str, resp: &mut Value) {
    let Some(content) = resp.get_mut("content").and_then(|c| c.as_array_mut()) else {
        return;
    };
    for item in content.iter_mut() {
        if item.get("type").and_then(|v| v.as_str()) != Some("text") {
            continue;
        }
        let Some(raw_text) = item.get("text").and_then(|v| v.as_str()) else {
            continue;
        };
        if let Ok(parsed) = serde_json::from_str::<Value>(raw_text) {
            let mut compact_val = compact_json_value(&parsed, 0);
            if let Some(obj) = compact_val.as_object_mut() {
                obj.insert("compact".to_string(), json!(true));
                obj.entry("tool".to_string()).or_insert_with(|| json!(tool));
            }
            if let Ok(serialized) = serde_json::to_string(&compact_val) {
                item["text"] = Value::String(serialized);
            }
        } else if raw_text.chars().count() > 360 {
            let mut cut: String = raw_text.chars().take(357).collect();
            cut.push_str("...");
            item["text"] = Value::String(cut);
        }
    }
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
    let is_dry_run = args
        .get("dry_run")
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
        && result.is_ok()
        && super::registry::effective_mutation_capability(tool, args)
            != super::registry::MutationCapability::ReadOnly;
    let is_replayed = result
        .as_ref()
        .ok()
        .and_then(|v| {
            v.get("structuredContent")
                .and_then(|sc| sc.get("replayed"))
                .and_then(|r| r.as_bool())
        })
        .unwrap_or(false);
    let op_id_val = args
        .get("op_id")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let (status, error, error_code) = if blocked_by_gate {
        (
            "blocked",
            Some("Blocked by weak-mode craft export gate".to_string()),
            Some("CRAFT_GATE_FAILED".to_string()),
        )
    } else {
        match result {
            Ok(_) if is_dry_run => ("dry_run", None, None),
            Ok(_) if is_replayed => ("replayed", None, None),
            Ok(_) => ("ok", None, None),
            Err(e) => {
                let code = super::errors::classify_tool_error(tool, e).code.to_string();
                (
                    "error",
                    Some(crate::audit_log::truncate_audit_text(e, 240)),
                    Some(code),
                )
            }
        }
    };
    let duration_ms = t0.elapsed().as_millis() as u64;
    let ts_unix_ms = crate::audit_log::now_unix_ms();
    let args_summary = crate::audit_log::summarize_args_redacted(args);
    let world_revision = {
        let wid = world_id
            .as_deref()
            .map(crate::projects::sanitize_world_id)
            .unwrap_or_else(|| state.workflows.active_id.read().clone());
        state
            .workflows
            .entries
            .read()
            .get(&wid)
            .map(|wf| wf.world.read().revision)
    };
    state
        .audit_log
        .record_tool_call(crate::audit_log::ToolCallRingEntry {
            seq: 0,
            ts_unix_ms,
            transport: "mcp".to_string(),
            tool: tool.to_string(),
            world_id: world_id.clone(),
            args_summary: args_summary.clone(),
            duration_ms,
            ok: matches!(status, "ok" | "dry_run" | "replayed"),
            error_code,
            error_message: error.clone(),
            world_revision,
        });
    // Record applied recipe steps ONLY for committed mutations (NEVER for dry_run or idempotent replay!)
    if status == "ok" && !is_dry_run && !is_replayed {
        let wid = world_id
            .as_deref()
            .map(crate::projects::sanitize_world_id)
            .unwrap_or_else(|| state.workflows.active_id.read().clone());
        if let Some(wf) = state.workflows.entries.read().get(&wid).cloned() {
            if tool == "ouranix_new_world" {
                wf.clear_recipe_steps();
            } else if crate::recipe::is_recordable_mcp_tool(tool) {
                let mut clean_args = args.clone();
                if let Some(obj) = clean_args.as_object_mut() {
                    obj.remove("world_id");
                    obj.remove("compact");
                    obj.remove("op_id");
                    obj.remove("dry_run");
                    obj.remove("expected_revision");
                }
                let part_id = args
                    .get("part_id")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string());
                let refspec_sha256 = wf
                    .world
                    .read()
                    .refspec
                    .as_ref()
                    .map(|r| r.refspec_sha256.clone())
                    .filter(|s| !s.is_empty());
                wf.record_recipe_step(crate::recipe::RecipeStep {
                    op: None,
                    tool: Some(tool.to_string()),
                    part_id,
                    save_as: None,
                    refspec_sha256,
                    args: clean_args,
                });
            }
        }
    }
    state.audit_log.record(crate::audit_log::AuditRecord {
        ts_unix_ms,
        channel: "mcp",
        actor,
        world_id,
        op: tool.to_string(),
        profile: Some(profile.to_string()),
        status,
        duration_ms,
        args_summary,
        error,
        dry_run: if is_dry_run { Some(true) } else { None },
        op_id: op_id_val,
        replayed: if is_replayed { Some(true) } else { None },
    });
}

async fn execute_tool_core(
    state: Arc<AppState>,
    tool: &str,
    args: &Value,
    query_world: Option<&str>,
) -> Result<Value, String> {
    validate_common_arg_pitfalls(tool, args)?;
    let envelope = super::mutation::MutationEnvelope::parse(args)?;
    let mut_cap = super::registry::effective_mutation_capability(tool, args);

    let arg_world = args
        .get("world_id")
        .and_then(|v| v.as_str())
        .or(query_world);

    // Slice A2: `MutationEnvelope` handling (`dry_run`, `op_id` idempotency, `expected_revision`)
    let mut inflight_guard: Option<super::mutation::OpInFlightGuard> = None;
    let mut op_world_wf: Option<Arc<crate::projects::WorkflowEntry>> = None;
    let mut op_rev_before: u64 = 0;

    if mut_cap != super::registry::MutationCapability::ReadOnly {
        if envelope.dry_run {
            match mut_cap {
                super::registry::MutationCapability::ExternalSideEffect => {
                    return Err(format!(
                        "dry_run_unsupported: '{}' performs external side effects (disk export/import/lifecycle/decision) and cannot be safely rolled back for dry_run.",
                        tool
                    ));
                }
                super::registry::MutationCapability::WorldTx => {
                    let wf = state.workflows.get_or_create(arg_world, None);
                    if let Some(exp_rev) = envelope.expected_revision {
                        let cur_rev = wf.world.read().revision;
                        if cur_rev != exp_rev {
                            return Err(format!(
                                "revision_conflict: world '{}' is at revision {}, expected {}.",
                                wf.id, cur_rev, exp_rev
                            ));
                        }
                    }
                    return super::mutation::run_world_tx_dry_run(
                        state,
                        wf,
                        tool,
                        args,
                        query_world,
                    )
                    .await;
                }
                _ => {}
            }
        } else {
            let wf = state.workflows.get_or_create(arg_world, None);
            // 1. Check `op_id` idempotency FIRST so network retries carrying `expected_revision`
            //    replay cleanly (`replayed: true`) instead of false-failing with REVISION_CONFLICT!
            if let Some(ref oid) = envelope.op_id {
                let args_hash = super::mutation::canonical_args_hash(tool, args);
                match state.mutation_ledger.begin_op(&wf.id, oid, &args_hash) {
                    super::mutation::BeginOpResult::Replay {
                        mut result,
                        revision_before,
                        revision_after,
                    } => {
                        super::registry::attach_structured_content(tool, &mut result);
                        super::mutation::attach_op_metadata(
                            &mut result,
                            oid,
                            true,
                            revision_before,
                            revision_after,
                            state.mutation_ledger.session_epoch_id(),
                        );
                        return Ok(result);
                    }
                    super::mutation::BeginOpResult::Conflict { existing_tool } => {
                        return Err(format!(
                            "op_id_conflict: op_id '{}' on world '{}' was already committed for '{}' with different arguments.",
                            oid, wf.id, existing_tool
                        ));
                    }
                    super::mutation::BeginOpResult::InProgress => {
                        return Err(format!(
                            "op_in_progress: op_id '{}' on world '{}' is currently executing concurrently.",
                            oid, wf.id
                        ));
                    }
                    super::mutation::BeginOpResult::Proceed(guard) => {
                        inflight_guard = Some(guard);
                    }
                }
            }
            // 2. Optimistic concurrency check (`expected_revision`) for fresh writes
            let cur_rev = wf.world.read().revision;
            if let Some(exp_rev) = envelope.expected_revision
                && tool != "ouranix_new_world"
                && cur_rev != exp_rev
            {
                return Err(format!(
                    "revision_conflict: world '{}' is at revision {}, expected {}.",
                    wf.id, cur_rev, exp_rev
                ));
            }
            op_rev_before = cur_rev;
            op_world_wf = Some(wf);
        }
    }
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

    let part_id_req = args
        .get("part_id")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let is_part_write_tool = matches!(
        tool,
        "ouranix_build_structure"
            | "ouranix_fill_box"
            | "ouranix_set_blocks"
            | "ouranix_replace_blocks"
            | "ouranix_sculpt_terrain"
            | "ouranix_erode_terrain"
            | "ouranix_terrain_brush"
            | "ouranix_sky_island"
            | "ouranix_scatter_forest"
            | "ouranix_eval_sculpt"
            | "ouranix_build_rotated"
            | "ouranix_sculpt_curve"
            | "ouranix_build_blueprint"
            | "ouranix_apply_voxel_bin"
            | "ouranix_build_mapart"
    );
    let replace_part = args
        .get("replace_part")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let pre_rev = if is_part_write_tool {
        let wf = state.workflows.get_or_create(arg_world, None);
        if replace_part && let Some(pid) = part_id_req {
            let dirty_opt = {
                let mut w = wf.world.write();
                if w.parts.contains_key(pid) {
                    w.reset_named_part(pid).ok().map(|(_, _, d)| d)
                } else {
                    None
                }
            };
            if let Some(dirty) = dirty_opt
                && !dirty.is_empty()
            {
                crate::server::broadcast_workflow_dirty(
                    &state,
                    &wf,
                    dirty,
                    &format!("局部返修前重置部件 {pid}"),
                );
            }
        }
        Some((wf.clone(), wf.world.read().revision))
    } else {
        None
    };

    match execute_tool_inner(state.clone(), tool, args, query_world).await {
        Ok(mut res) => {
            if let Some((wf, rev_before)) = pre_rev {
                if let Some(pid) = part_id_req {
                    let kind_str = args
                        .get("kind")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .trim();
                    let mut w = wf.world.write();
                    if w.revision != rev_before {
                        let op_short = tool.strip_prefix("ouranix_").unwrap_or(tool);
                        if let Some(rec) = w.record_part_from_last_tx(pid, op_short, kind_str) {
                            state.tcp_part_ledger.record_part(
                                &wf.id,
                                w.uid,
                                crate::tcp_weak::PartRecordSpec {
                                    explicit_id: Some(&rec.part_id),
                                    op: op_short,
                                    kind: kind_str,
                                    bounds: rec.bounds,
                                    blocks: rec.voxel_count,
                                    revision: w.revision,
                                },
                            );
                        }
                    }
                } else if !matches!(
                    tool,
                    "ouranix_sculpt_terrain"
                        | "ouranix_erode_terrain"
                        | "ouranix_terrain_brush"
                        | "ouranix_scatter_forest"
                        | "ouranix_replace_blocks"
                ) {
                    let (changed_rev, tx_blocks, cur_parts) = {
                        let w = wf.world.read();
                        (w.revision != rev_before, w.last_tx_blocks, w.parts.len())
                    };
                    if changed_rev && tx_blocks >= 64 {
                        let warn_msg = format!(
                            "Wrote {} blocks via `{}` without `part_id` (world currently has {} named part(s)). Pass `part_id` (e.g. 'main_hall', 'north_roof') on architectural writes so `audit_craft` passes NO_NAMED_PARTS, `see(mode='parts_color')` works, and local repair is enabled.",
                            tx_blocks, tool, cur_parts
                        );
                        if let Some(arr) = res.get_mut("content").and_then(|v| v.as_array_mut())
                            && let Some(first) = arr.first_mut()
                            && let Some(raw_txt) = first.get("text").and_then(|v| v.as_str())
                            && let Ok(mut parsed) = serde_json::from_str::<Value>(raw_txt)
                            && let Some(obj) = parsed.as_object_mut()
                        {
                            obj.insert("unnamed_write_warning".to_string(), json!(warn_msg));
                            if let Ok(updated) = serde_json::to_string_pretty(&parsed) {
                                first["text"] = Value::String(updated);
                            }
                        }
                    }
                }
            }
            if tool == "ouranix_capture_camera" {
                record_capture_dedup(&state, arg_world, args, &res);
            }
            if let Some(guard) = inflight_guard
                && let Some(ref oid) = envelope.op_id
            {
                let rev_after = op_world_wf
                    .as_ref()
                    .map(|wf| wf.world.read().revision)
                    .unwrap_or(op_rev_before);
                super::registry::attach_structured_content(tool, &mut res);
                super::mutation::attach_op_metadata(
                    &mut res,
                    oid,
                    false,
                    op_rev_before,
                    rev_after,
                    state.mutation_ledger.session_epoch_id(),
                );
                guard.commit(tool, &res, op_rev_before, rev_after);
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
            st.clone(),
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

        // Verify `?profile=progressive` exposes 15 compact tools (14 core + discover_tools) with >67% size reduction
        let list_full = handle_mcp_payload_with_options(
            st.clone(),
            json!({"jsonrpc":"2.0","id":10,"method":"tools/list","params":{}}),
            None,
            crate::weak_mode::McpProfile::Full,
            &McpDomainFilter::default(),
        )
        .await
        .expect("full tools/list");
        let list_prog = handle_mcp_payload_with_options(
            st.clone(),
            json!({"jsonrpc":"2.0","id":11,"method":"tools/list","params":{}}),
            None,
            crate::weak_mode::McpProfile::Progressive,
            &McpDomainFilter::default(),
        )
        .await
        .expect("progressive tools/list");
        let prog_tools = list_prog["result"]["tools"].as_array().unwrap();
        assert_eq!(prog_tools.len(), 15);
        assert!(
            prog_tools
                .iter()
                .any(|t| t["name"] == "ouranix_discover_tools")
        );
        assert!(prog_tools.iter().any(|t| t["name"] == "ouranix_fix"));
        assert!(
            prog_tools
                .iter()
                .any(|t| t["name"] == "ouranix_design_choice")
        );
        let full_bytes = serde_json::to_string(&list_full).unwrap().len();
        let prog_bytes = serde_json::to_string(&list_prog).unwrap().len();
        assert!(
            prog_bytes * 3 < full_bytes,
            "Progressive manifest ({prog_bytes}B) should be <1/3 of full manifest ({full_bytes}B)"
        );

        // Verify `ouranix_discover_tools(domain='mods')` expands full mod schemas on demand
        let disc_mods = handle_mcp_payload_with_options(
            st.clone(),
            json!({"jsonrpc":"2.0","id":12,"method":"tools/call","params":{"name":"ouranix_discover_tools","arguments":{"domain":"mods"}}}),
            None,
            crate::weak_mode::McpProfile::Progressive,
            &McpDomainFilter::default(),
        )
        .await
        .expect("discover mods");
        let disc_txt = disc_mods["result"]["content"][0]["text"].as_str().unwrap();
        let disc_val: Value = serde_json::from_str(disc_txt).unwrap();
        assert_eq!(disc_val["ok"], json!(true));
        assert!(disc_val["matched_count"].as_u64().unwrap() >= 3);
        assert!(disc_txt.contains("ouranix_list_mod_blocks"));

        // Verify `compact: true` shrinks tool JSON receipts and tags `compact: true`
        let full_info = handle_mcp_payload_with_options(
            st.clone(),
            json!({"jsonrpc":"2.0","id":13,"method":"tools/call","params":{"name":"ouranix_world_info","arguments":{}}}),
            None,
            crate::weak_mode::McpProfile::Progressive,
            &McpDomainFilter::default(),
        )
        .await
        .expect("full world_info");
        let compact_info = handle_mcp_payload_with_options(
            st.clone(),
            json!({"jsonrpc":"2.0","id":14,"method":"tools/call","params":{"name":"ouranix_world_info","arguments":{"compact":true}}}),
            None,
            crate::weak_mode::McpProfile::Progressive,
            &McpDomainFilter::default(),
        )
        .await
        .expect("compact world_info");
        let full_info_txt = full_info["result"]["content"][0]["text"].as_str().unwrap();
        let compact_info_txt = compact_info["result"]["content"][0]["text"]
            .as_str()
            .unwrap();
        let compact_parsed: Value = serde_json::from_str(compact_info_txt).unwrap();
        assert_eq!(compact_parsed["compact"], json!(true));
        assert!(
            compact_info_txt.len() < full_info_txt.len(),
            "compact receipt ({}B) should be smaller than full ({}B)",
            compact_info_txt.len(),
            full_info_txt.len()
        );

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

    #[tokio::test]
    async fn weak_profile_blocks_all_four_export_tools_before_craft_pass() {
        let (st, tmp) = crate::server::make_test_app_state("weak_export_gate_all4");

        // Build a bare unnamed box (violates craft gate: NO_NAMED_PARTS / flat box)
        let _ = handle_mcp_payload_with_options(
            st.clone(),
            json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "tools/call",
                "params": {
                    "name": "ouranix_fill_box",
                    "arguments": {
                        "world_id": "gate_w",
                        "x0": -3, "y0": 64, "z0": -3,
                        "x1": 3, "y1": 68, "z1": 3,
                        "block": "stone_bricks"
                    }
                }
            }),
            Some("gate_w"),
            crate::weak_mode::McpProfile::Weak,
            &McpDomainFilter::default(),
        )
        .await
        .expect("fill_box");

        // ALL 4 export tools MUST be blocked by Weak Craft Gate on HTTP `/mcp?profile=weak`
        for (idx, tool_name) in [
            "ouranix_export_world",
            "ouranix_export_litematic",
            "ouranix_export_schem",
            "ouranix_export_schematic",
        ]
        .iter()
        .enumerate()
        {
            let resp = handle_mcp_payload_with_options(
                st.clone(),
                json!({
                    "jsonrpc": "2.0",
                    "id": idx + 2,
                    "method": "tools/call",
                    "params": {
                        "name": tool_name,
                        "arguments": {
                            "world_id": "gate_w",
                            "filename": format!("blocked_{idx}")
                        }
                    }
                }),
                Some("gate_w"),
                crate::weak_mode::McpProfile::Weak,
                &McpDomainFilter::default(),
            )
            .await
            .expect("gated export call");
            let txt = resp["result"]["content"][0]["text"]
                .as_str()
                .expect("text payload");
            let parsed: Value = serde_json::from_str(txt).expect("json body");
            assert_eq!(
                parsed["ok"],
                json!(false),
                "{tool_name} must be blocked under ?profile=weak, got: {parsed}"
            );
            assert_eq!(
                parsed["code"],
                json!("CRAFT_GATE_FAILED"),
                "{tool_name} missing code=CRAFT_GATE_FAILED: {parsed}"
            );
            assert_eq!(
                parsed["blocked_by"],
                json!("WEAK_MODE_CRAFT_GATE"),
                "{tool_name} missing blocked_by=WEAK_MODE_CRAFT_GATE: {parsed}"
            );
        }

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
