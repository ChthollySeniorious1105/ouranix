//! Typed parameter contracts and schema-alignment validators for MCP & Pure-TCP tools.
//!
//! - **Is / Is not**: Deserializes and validates tool arguments (`validate_tool_args`) before dispatch,
//!   and hosts automated API contract regression tests; not a tool dispatcher itself.
//! - **Must / Must not**: MUST reject malformed parameter types (e.g., string where integer expected,
//!   non-6-element `bounds`) with clear error messages while honoring documented aliases (`from`/`from_block`,
//!   `to`/`to_block`). MUST NOT silently accept unknown extra required shapes or drift from `manifest.json`
//!   (49 tools) / `weak_mode.rs` (14 tools).
//! - **Boundaries & caveats**: Unknown optional fields are tolerated on structs unless `deny_unknown_fields`
//!   is explicitly enabled so forwards-compatible client metadata (such as `world` or `part_id`) passes cleanly.

use serde::Deserialize;
use serde_json::Value;

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum StringOrList {
    Single(String),
    Many(Vec<String>),
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum TargetSpec {
    Single(String),
    Many(Vec<Value>),
}

#[derive(Debug, Clone, Deserialize)]
pub struct NewWorldArgs {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub mc_version: Option<String>,
    #[serde(default)]
    pub mod_loader: Option<String>,
    #[serde(default)]
    pub min_y: Option<i32>,
    #[serde(default)]
    pub max_y: Option<i32>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct FillBoxArgs {
    pub x0: i32,
    pub y0: i32,
    pub z0: i32,
    pub x1: i32,
    pub y1: i32,
    pub z1: i32,
    pub block: String,
    #[serde(default)]
    pub hollow: Option<bool>,
    #[serde(default)]
    pub only_air: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ReplaceBlocksArgs {
    #[serde(default, alias = "from_block")]
    pub from: Option<StringOrList>,
    #[serde(default, alias = "to_block")]
    pub to: Option<TargetSpec>,
    #[serde(default)]
    pub to_palette: Option<Vec<Value>>,
    #[serde(default)]
    pub bounds: Option<[i32; 6]>,
    #[serde(default)]
    pub solve_palette_only: Option<bool>,
    #[serde(default)]
    pub gradient_mode: Option<String>,
    #[serde(default)]
    pub gradient_stops: Option<Vec<String>>,
    #[serde(default)]
    pub probability: Option<f32>,
    #[serde(default)]
    pub only_exposed: Option<bool>,
    #[serde(default)]
    pub preserve_properties: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ExportWorldArgs {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub format: Option<String>,
    #[serde(default)]
    pub mc_version: Option<String>,
    #[serde(default)]
    pub litematic_version: Option<i32>,
    #[serde(default)]
    pub bounds: Option<[i32; 6]>,
    #[serde(default)]
    pub patch_world_dir: Option<String>,
    #[serde(default)]
    pub backup: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct InspectRegionArgs {
    #[serde(default)]
    pub mode: Option<String>,
    #[serde(default)]
    pub bounds: Option<[i32; 6]>,
    #[serde(default)]
    pub auto_remove_max_size: Option<i32>,
    #[serde(default)]
    pub largest_is_grounded: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UndoArgs {
    #[serde(default, alias = "bounds")]
    pub bbox: Option<[i32; 6]>,
    #[serde(default, alias = "tag")]
    pub label: Option<String>,
    #[serde(default)]
    pub steps: Option<u64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PaletteHarmonyArgs {
    #[serde(default, alias = "seed_block", alias = "color")]
    pub anchor: Option<String>,
    #[serde(default)]
    pub harmony: Option<String>,
    #[serde(default)]
    pub contrast: Option<String>,
    #[serde(default)]
    pub roof_tone: Option<String>,
    #[serde(default)]
    pub exclude_gravity: Option<bool>,
    #[serde(default)]
    pub include_mods: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ImportWorldArgs {
    pub path: String,
    #[serde(default)]
    pub offset: Option<[i32; 3]>,
    #[serde(default)]
    pub crop: Option<[i32; 4]>,
    #[serde(default)]
    pub clear_first: Option<bool>,
    #[serde(default)]
    pub rotate_y: Option<i32>,
    #[serde(default)]
    pub mirror_x: Option<bool>,
    #[serde(default)]
    pub mirror_z: Option<bool>,
    #[serde(default)]
    pub skip_air: Option<bool>,
    #[serde(default)]
    pub region: Option<String>,
}

fn check_typed<T: for<'de> Deserialize<'de>>(tool: &str, args: &Value) -> Result<(), String> {
    serde_json::from_value::<T>(args.clone())
        .map(|_| ())
        .map_err(|e| format!("Invalid parameters for '{}': {}", tool, e))
}

/// Validate incoming JSON tool arguments against typed Rust structs before dispatch.
pub fn validate_tool_args(tool: &str, args: &Value) -> Result<(), String> {
    if !args.is_object() && !args.is_null() {
        return Err(format!("Parameters for '{}' must be a JSON object", tool));
    }
    match tool {
        "ouranix_new_world" => check_typed::<NewWorldArgs>(tool, args),
        "ouranix_fill_box" => check_typed::<FillBoxArgs>(tool, args),
        "ouranix_replace_blocks" => check_typed::<ReplaceBlocksArgs>(tool, args),
        "ouranix_export_world" => check_typed::<ExportWorldArgs>(tool, args),
        "ouranix_inspect_region" => check_typed::<InspectRegionArgs>(tool, args),
        "ouranix_undo" => check_typed::<UndoArgs>(tool, args),
        "ouranix_import_world" => check_typed::<ImportWorldArgs>(tool, args),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color_gradient::{is_architectural_gradient_block, solve_palette_harmony};
    use crate::export_mca::{export_litematic_with_version, export_schem_v3, export_world_mc12111};
    use crate::import_world::{import_schematic_bytes, import_world_or_schem, ImportOptions};
    use crate::mc_version::McVersion;
    use crate::mcp::{dispatch_build, dispatch_io, tools_manifest};
    use crate::palette::{classify_shape, is_vanilla_non_cube_baked_model, BlockShape};
    use crate::projects::{decode_world_ovz, encode_world_ovz};
    use crate::world::{BlockEntityData, SlotItem, VanillaEntity, World};
    use serde_json::json;
    use std::collections::{BTreeMap, HashSet};
    use std::path::{Path, PathBuf};
    use std::sync::Arc;

    fn make_test_state(tag: &str) -> (Arc<crate::server::AppState>, PathBuf) {
        let assets = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
        let tmp = std::env::temp_dir().join(format!("ouranix_contract_{}_{}", tag, std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let mods = Arc::new(parking_lot::RwLock::new(crate::mods::ModRegistry::init(
            assets.clone(),
            tmp.join("mods"),
        )));
        let lib = Arc::new(parking_lot::RwLock::new(crate::library::AssetLibrary::init(
            tmp.join("library"),
            assets.clone(),
            None,
        )));
        let wf = crate::projects::WorkflowManager::init(assets.clone(), tmp.join("projects"), mods.clone());
        let st = Arc::new(crate::server::AppState {
            workflows: wf,
            mods,
            library: lib,
            prompt_perturb: Arc::new(parking_lot::RwLock::new(crate::micro_details::PromptPerturbConfig::default())),
            user_config: Arc::new(parking_lot::RwLock::new(crate::server::OuranixUserConfig::default())),
            config_path: tmp.join("ouranix_config.json"),
            sse_sessions: Arc::new(parking_lot::RwLock::new(std::collections::HashMap::new())),
            studio_jobs: Arc::new(parking_lot::RwLock::new(std::collections::HashMap::new())),
            assets_dir: assets,
            exports_dir: tmp.join("exports"),
            web_dir: tmp.join("web"),
            port: 7860,
            tcp_port: 0,
            allow_remote: false,
            trusted_proxy: false,
            auth_token: None,
            audit_log: Arc::new(crate::audit_log::AuditLogger::noop()),
            http_inflight_sem: Arc::new(tokio::sync::Semaphore::new(crate::server::DEFAULT_HTTP_MAX_CONCURRENT)),
            http_rate_limiter: Arc::new(parking_lot::Mutex::new(crate::server::HttpRateLimiter::for_mode(false))),
        });
        (st, tmp)
    }

    #[test]
    fn test_all_49_manifest_and_14_weak_tools_dispatch_coverage() {
        let manifest = tools_manifest();
        let arr = manifest.as_array().expect("manifest array");
        assert_eq!(arr.len(), 49, "Canonical MCP manifest must contain exactly 49 tools");

        let mut manifest_names: HashSet<String> = HashSet::new();
        for tool in arr {
            let name = tool["name"].as_str().expect("tool name").to_string();
            assert!(manifest_names.insert(name.clone()), "Duplicate tool name in manifest: {}", name);
            let handled = name == "ouranix_template"
                || name == "ouranix_capture_camera"
                || dispatch_build::handles(&name)
                || dispatch_io::handles(&name);
            assert!(handled, "Manifest tool '{}' is not routed by any Rust dispatcher!", name);
            assert_eq!(tool["inputSchema"]["type"], "object", "Tool '{}' must declare object inputSchema", name);
            if let Some(reqs) = tool["inputSchema"].get("required").and_then(|v| v.as_array()) {
                let props = tool["inputSchema"]["properties"].as_object().expect("properties object");
                for r in reqs {
                    let rk = r.as_str().expect("required key string");
                    assert!(
                        props.contains_key(rk),
                        "Tool '{}' lists required '{}' not declared in properties",
                        name,
                        rk
                    );
                }
            }
        }

        // Weak-mode 14 tools must be a strict subset of canonical 49 manifest tools
        let weak_val = crate::weak_mode::weak_tools_manifest();
        let weak_arr = weak_val.as_array().expect("weak manifest array");
        assert_eq!(weak_arr.len(), 14, "Weak mode manifest must contain exactly 14 tools");
        for wt in weak_arr {
            let wn = wt["name"].as_str().expect("weak tool name");
            assert!(
                manifest_names.contains(wn),
                "Weak tool '{}' missing from canonical 49-tool manifest",
                wn
            );
        }

        // Typed validator smoke checks (valid aliases + invalid type rejection)
        assert!(validate_tool_args("ouranix_replace_blocks", &json!({"from_block": "stone", "to_block": "cobblestone"})).is_ok());
        assert!(validate_tool_args("ouranix_replace_blocks", &json!({"from": ["stone", "dirt"], "to": "oak_planks", "bounds": [0, 64, 0, 5, 68, 5]})).is_ok());
        assert!(validate_tool_args("ouranix_replace_blocks", &json!({"bounds": [0, 1, 2]})).is_err(), "Malformed 3-elem bounds must fail typed validation");
        assert!(validate_tool_args("ouranix_fill_box", &json!({"x0": "bad", "y0": 0, "z0": 0, "x1": 1, "y1": 1, "z1": 1, "block": "stone"})).is_err());
        assert!(validate_tool_args("ouranix_undo", &json!({"tag": "roof", "bounds": [0, 60, 0, 10, 70, 10], "steps": 2})).is_ok());
        assert!(serde_json::from_value::<PaletteHarmonyArgs>(json!({"anchor": "#8C5A3C", "harmony": "analogous"})).is_ok());
    }

    #[test]
    fn test_palette_harmony_never_picks_lever_or_technical_blocks() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let w = World::new(&assets);

        // Explicitly confirm known culprit blocks are blocked by architectural filter
        for bad in [
            "lever",
            "test_instance_block",
            "test_block",
            "command_block",
            "repeating_command_block",
            "chain_command_block",
            "structure_block",
            "structure_void",
            "jigsaw",
            "barrier",
            "light",
            "oak_shelf",
            "copper_golem_statue",
            "piston_head",
            "turtle_egg",
            "tripwire_hook",
        ] {
            assert!(
                !is_architectural_gradient_block(bad, true),
                "Non-architectural block '{}' must NEVER pass is_architectural_gradient_block",
                bad
            );
        }

        let anchors = [
            "#FFFFFF", "#111111", "#8C5A3C", "#4A6B5C", "#C8A882", "#556677",
            "#9B3B2E", "#D4AF37", "#2D4059", "#7A6A53", "#B86F52", "#607D8B",
            "#E2D5C0", "#3D352E", "#6F8FAF", "#A67B5B", "#5B6E58", "#8B4513",
            "#708090", "#C0C0C0", "#483C32", "#9E7B66", "#36454F", "#B0A08D",
        ];
        let harmonies = ["analogous", "complementary_muted", "split_complementary", "earth_tonal"];

        for anchor in anchors {
            for harmony in harmonies {
                let res = solve_palette_harmony(
                    &w,
                    &json!({ "anchor": anchor, "harmony": harmony, "exclude_gravity": true }),
                )
                .unwrap_or_else(|e| panic!("solve_palette_harmony({},{}) failed: {}", anchor, harmony, e));

                let mut picked: Vec<String> = Vec::new();
                for k in ["foundation", "wall", "trim", "roof", "accent"] {
                    if let Some(s) = res.get(k).and_then(|v| v.as_str()) {
                        picked.push(s.to_string());
                    }
                }
                for rk in ["wall_ramp", "roof_ramp", "road_ramp"] {
                    if let Some(arr) = res.get(rk).and_then(|v| v.as_array()) {
                        for item in arr {
                            if let Some(s) = item.as_str() {
                                picked.push(s.to_string());
                            }
                        }
                    }
                }
                assert!(!picked.is_empty());
                for blk in picked {
                    let short = blk.strip_prefix("minecraft:").unwrap_or(&blk);
                    assert_ne!(short, "lever", "palette_harmony({}, {}) picked lever!", anchor, harmony);
                    assert_ne!(short, "test_instance_block", "palette_harmony({}, {}) picked test_instance_block!", anchor, harmony);
                    assert_ne!(short, "test_block", "palette_harmony({}, {}) picked test_block!", anchor, harmony);
                    assert!(
                        is_architectural_gradient_block(short, true),
                        "palette_harmony({}, {}) picked non-architectural block '{}'",
                        anchor,
                        harmony,
                        short
                    );
                    assert_eq!(
                        classify_shape(short, short),
                        BlockShape::FullCube,
                        "palette_harmony({}, {}) picked non-FullCube '{}'",
                        anchor,
                        harmony,
                        short
                    );
                    assert!(
                        !is_vanilla_non_cube_baked_model(short),
                        "palette_harmony({}, {}) picked baked non-cube '{}'",
                        anchor,
                        harmony,
                        short
                    );
                }
            }
        }
    }

    #[test]
    fn test_tcp_readme_example_assert_craft_pass_replace_aliases_and_no_stale_diff() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        rt.block_on(async {
            let (st, tmp) = make_test_state("tcp_readme_contract");
            let mut session_world: Option<String> = Some("readme_contract_world".to_string());
            let mut last_hash: Option<String> = None;

            // 1. palette_harmony from README example
            let ph = crate::tcp_weak::handle_tcp_request(
                st.clone(),
                json!({"id": 1, "op": "palette_harmony", "args": {"anchor": "#8C5A3C", "harmony": "analogous"}}),
                &mut session_world,
                &mut last_hash,
            )
            .await;
            assert_eq!(ph["verdict"], "pass", "palette_harmony failed: {}", ph);
            let pal = &ph["data"];
            let wall0 = pal["wall_ramp"][0].as_str().expect("wall_ramp[0]");
            let trim = pal["trim"].as_str().expect("trim");
            let roof = pal["roof"].as_str().expect("roof");
            assert_ne!(wall0, "lever");

            // 2. Pipe build from README example (with extra landscape/lanterns so craft audit passes cleanly)
            let pipe_resp = crate::tcp_weak::handle_tcp_request(
                st.clone(),
                json!({
                    "id": 2,
                    "op": "pipe",
                    "args": {
                        "steps": [
                            {"op": "sculpt_terrain", "part_id": "site", "args": {"cx": 0, "cz": 0, "rx": 24, "rz": 24, "profile": "flat", "base_y": 64}},
                            {"op": "build_structure", "part_id": "hall", "args": {"kind": "hall_box", "cx": 0, "y": 64, "cz": 0, "w": 15, "h": 11, "d": 13, "wall": wall0, "trim": trim, "porch_side": "south", "jetty": true}},
                            {"op": "build_structure", "part_id": "roof", "args": {"kind": "parametric_roof", "cx": 0, "y": "@hall.roof_y", "cz": 0, "w": 17, "d": 15, "h": 7, "block": roof, "profile": "concave"}},
                            {"op": "build_structure", "part_id": "tree_e", "args": {"kind": "tree", "x": 14, "y": 65, "z": 10, "species": "oak", "height": 9}},
                            {"op": "build_structure", "part_id": "tree_w", "args": {"kind": "tree", "x": -14, "y": 65, "z": -8, "species": "birch", "height": 8}}
                        ]
                    }
                }),
                &mut session_world,
                &mut last_hash,
            )
            .await;
            assert_eq!(pipe_resp["verdict"], "pass", "pipe failed: {}", pipe_resp);

            // 3. `replace_blocks` MUST recognize BOTH `from_block` AND `to_block`!
            let rep_ok = crate::tcp_weak::handle_tcp_request(
                st.clone(),
                json!({
                    "id": 3,
                    "op": "replace_blocks",
                    "args": {
                        "from_block": wall0,
                        "to_block": "stone_bricks",
                        "bounds": [-10, 64, -10, 10, 76, 10]
                    }
                }),
                &mut session_world,
                &mut last_hash,
            )
            .await;
            assert_eq!(rep_ok["verdict"], "pass", "replace_blocks(from_block, to_block) failed: {}", rep_ok);
            assert!(
                rep_ok["data"]["replaced_blocks"].as_u64().unwrap_or(0) > 0,
                "replace_blocks(from_block, to_block) must actually replace blocks: {}",
                rep_ok
            );
            assert!(
                rep_ok.get("diff_summary").is_some(),
                "Mutating replace_blocks must return its own diff_summary"
            );

            // 4. `audit_craft` MUST ALWAYS include structured `data.verdict` (never dropped when >6000 chars!)
            let audit_resp = crate::tcp_weak::handle_tcp_request(
                st.clone(),
                json!({"id": 4, "op": "inspect_region", "args": {"mode": "audit_craft"}}),
                &mut session_world,
                &mut last_hash,
            )
            .await;
            assert!(
                audit_resp.get("data").and_then(|v| v.as_object()).is_some(),
                "audit_craft receipt must ALWAYS carry a non-empty `data` object (never dropped on truncation!): {}",
                audit_resp
            );
            assert_eq!(
                audit_resp["data"].get("verdict").and_then(|v| v.as_str()),
                Some("PASS"),
                "README #1 example must actually PASS audit_craft so assert_craft_pass() succeeds: {}",
                audit_resp
            );
            assert!(
                audit_resp.get("diff_summary").is_none(),
                "Read-only audit_craft must NEVER echo previous op's diff_summary"
            );

            // 5. `template(action="list")` and `export_world` MUST NEVER echo previous op's `diff_summary`!
            let tmpl_list = crate::tcp_weak::handle_tcp_request(
                st.clone(),
                json!({"id": 5, "op": "template", "args": {"action": "list"}}),
                &mut session_world,
                &mut last_hash,
            )
            .await;
            assert!(
                tmpl_list.get("diff_summary").is_none(),
                "Read-only template(list) must NEVER leak stale diff_summary: {}",
                tmpl_list
            );

            // 6. Export (even if blocked or passing) must NEVER carry a stale diff_summary from an earlier write!
            let exp_resp = crate::tcp_weak::handle_tcp_request(
                st.clone(),
                json!({"id": 6, "op": "export_world", "args": {"name": "readme_test", "format": "litematic"}}),
                &mut session_world,
                &mut last_hash,
            )
            .await;
            assert!(
                exp_resp.get("diff_summary").is_none(),
                "export_world must NEVER echo previous op's diff_summary: {}",
                exp_resp
            );

            // 7. No-op replace_blocks (0 matches) must NOT echo an earlier write's diff_summary!
            let noop_rep = crate::tcp_weak::handle_tcp_request(
                st.clone(),
                json!({"id": 7, "op": "replace_blocks", "args": {"from_block": "diamond_block", "to_block": "gold_block"}}),
                &mut session_world,
                &mut last_hash,
            )
            .await;
            assert!(
                noop_rep.get("diff_summary").is_none(),
                "No-op replace_blocks (0 matches) must NOT leak previous op's diff_summary: {}",
                noop_rep
            );

            let _ = std::fs::remove_dir_all(&tmp);
        });
    }

    #[test]
    fn test_audit_floating_and_auto_repair_preserves_lily_pads_kelp_vines_and_signs() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let mut w = World::new(&assets);
        let dirt = w.palette.get_or_insert("dirt");
        let stone = w.palette.get_or_insert("stone_bricks");
        let water = w.palette.get_or_insert("water");
        let lily = w.palette.get_or_insert("lily_pad");
        let kelp_plant = w.palette.get_or_insert("kelp_plant");
        let kelp = w.palette.get_or_insert("kelp");
        let seagrass = w.palette.get_or_insert("seagrass");
        let vine = w.palette.get_or_insert("vine");
        let cave_vines = w.palette.get_or_insert("cave_vines");
        let slab_b = w.palette.get_or_insert("oak_slab[type=bottom]");
        let stand_sign = w.palette.get_or_insert("oak_sign[rotation=0]");
        let wall_sign_exp = w.palette.get_or_insert("oak_wall_sign[facing=south]");
        let wall_sign_bare = w.palette.get_or_insert("oak_wall_sign");
        let hang_sign = w.palette.get_or_insert("oak_hanging_sign[rotation=0]");

        // Build a 13x13 grounded pond (bed at y=62, water at y=63..64, bank at y=64)
        for z in -6..=6 {
            for x in -6..=6 {
                w.set_id(x, 62, z, dirt);
                if x.abs() == 6 || z.abs() == 6 {
                    w.set_id(x, 63, z, stone);
                    w.set_id(x, 64, z, stone);
                } else {
                    w.set_id(x, 63, z, water);
                    w.set_id(x, 64, z, water);
                }
            }
        }
        // Place 7 lily pads floating naturally on the water surface (y=65 over water y=64)!
        let lily_coords = [(-3, 65, -2), (-1, 65, -3), (0, 65, 0), (2, 65, 1), (3, 65, -1), (-2, 65, 3), (1, 65, 3)];
        for &(lx, ly, lz) in &lily_coords {
            w.set_id(lx, ly, lz, lily);
        }
        // Underwater kelp & seagrass on the pond bed
        w.set_id(-4, 63, 0, kelp_plant);
        w.set_id(-4, 64, 0, kelp);
        w.set_id(4, 63, 0, seagrass);

        // Build a stone wall + beam on the north bank (z=-6) with vines & signs
        for y in 65..=68 {
            for x in -2..=2 {
                w.set_id(x, y, -6, stone);
            }
        }
        w.set_id(0, 68, -5, stone); // projecting beam
        w.set_id(-2, 67, -5, vine);
        w.set_id(-2, 66, -5, vine); // hanging curtain vine
        w.set_id(0, 67, -5, cave_vines); // hanging under beam
        w.set_id(1, 66, -5, wall_sign_exp); // facing=south -> backed by z=-6
        w.set_id(2, 66, -5, wall_sign_bare); // bare oak_wall_sign backed by z=-6
        w.set_id(-1, 65, -5, slab_b);
        w.set_id(-1, 66, -5, stand_sign); // standing sign on bottom slab (valid in MC!)
        w.set_id(0, 68, -4, stone);
        w.set_id(0, 67, -4, hang_sign); // hanging sign under beam

        // Also place 1 genuinely floating stone block in mid-air AND 1 genuinely floating lily pad over air!
        w.set_id(0, 75, 0, stone);
        w.set_id(4, 75, 4, lily);

        let (rep, _dirty) = crate::ops_geom::op_inspect_region(
            &mut w,
            &json!({
                "mode": "audit_floating",
                "bounds": [-6, 62, -6, 6, 76, 6],
                "auto_remove_max_size": 4
            }),
        )
        .expect("audit_floating");

        // All 7 pond lily pads MUST survive auto_repair completely untouched!
        for &(lx, ly, lz) in &lily_coords {
            assert_eq!(w.get_id(lx, ly, lz), lily, "Pond lily pad at ({},{},{}) must NOT be deleted!", lx, ly, lz);
        }
        // Kelp, seagrass, vines, and all 3 sign styles MUST survive untouched with 0 attachment violations!
        assert_eq!(w.get_id(-4, 63, 0), kelp_plant);
        assert_eq!(w.get_id(-4, 64, 0), kelp);
        assert_eq!(w.get_id(4, 63, 0), seagrass);
        assert_eq!(w.get_id(-2, 66, -5), vine);
        assert_eq!(w.get_id(0, 67, -5), cave_vines);
        assert_eq!(w.get_id(-1, 66, -5), stand_sign);
        assert_eq!(w.get_id(1, 66, -5), wall_sign_exp);
        assert_eq!(w.get_id(2, 66, -5), wall_sign_bare);
        assert_eq!(w.get_id(0, 67, -4), hang_sign);

        // The 2 genuinely floating mid-air blocks (sky stone + sky lily pad) MUST have been cleaned!
        assert_eq!(w.get_id(0, 75, 0), 0, "Genuinely floating sky stone must be removed");
        assert_eq!(w.get_id(4, 75, 4), 0, "Genuinely floating mid-air lily pad over air must be removed");
        assert_eq!(
            rep["attachment_violation_count"].as_u64().unwrap_or(99),
            0,
            "Valid pond lily pads, kelp, vines, and signs must have 0 attachment violations: {}",
            rep
        );
    }

    #[test]
    fn test_v142_shelf_waterlogged_vanilla_entities_and_details_pack() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let tmp = std::env::temp_dir().join(format!("ouranix_test_v142_full_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();

        let mut w = World::new(&assets);
        w.set_mc_version(McVersion::V26_3, false);

        // 1. Pillar 1: *_shelf recessed 5/16 model + 3-slot shelf item visuals + new MC 1.21.5-26.2 models
        let shelf_s = w.palette.get_or_insert("oak_shelf[facing=south]");
        let shelf_e = w.palette.get_or_insert("pale_oak_shelf[facing=east,side_chain=center]");
        let golem_stand = w.palette.get_or_insert("weathered_copper_golem_statue[facing=south,copper_golem_pose=standing]");
        let golem_star = w.palette.get_or_insert("oxidized_copper_golem_statue[facing=west,copper_golem_pose=star]");
        let piston_up = w.palette.get_or_insert("piston_head[facing=up]");
        let eggs3 = w.palette.get_or_insert("turtle_egg[eggs=3]");
        let bulb_lit = w.palette.get_or_insert("waxed_copper_bulb[lit=true]");
        let bulb_off = w.palette.get_or_insert("waxed_copper_bulb[lit=false]");

        assert!(w.palette.vis(shelf_s).baked_model.is_some(), "oak_shelf must have recessed baked model");
        assert!(!w.palette.vis(shelf_s).is_full_cube);
        assert!(w.palette.vis(shelf_e).baked_model.as_ref().unwrap().boxes.len() < w.palette.vis(shelf_s).baked_model.as_ref().unwrap().boxes.len());
        assert!(w.palette.vis(golem_stand).baked_model.is_some());
        assert!(w.palette.vis(golem_star).baked_model.is_some());
        assert!(w.palette.vis(piston_up).baked_model.is_some());
        assert_eq!(w.palette.vis(eggs3).baked_model.as_ref().unwrap().boxes.len(), 6);
        assert!(w.palette.vis(bulb_lit).emissive, "lit copper_bulb must be emissive");
        assert!(!w.palette.vis(bulb_off).emissive, "unlit copper_bulb must NOT be emissive");

        // Verify shelf 3-slot item meshing increases vertex count when items are attached
        w.set_id(2, 64, 2, shelf_s);
        let mesh_empty = crate::mesher::mesh_chunk_binary(&w, 0, 0);
        let op_empty = u32::from_le_bytes(mesh_empty[16..20].try_into().unwrap());
        w.set_block_entity(2, 64, 2, BlockEntityData {
            kind: "shelf".into(),
            front_lines: Vec::new(),
            back_lines: Vec::new(),
            text_color: String::new(),
            glowing: false,
            patterns: Vec::new(),
            items: vec![
                SlotItem { slot: 0, id: "minecraft:nether_star".into(), count: 1 },
                SlotItem { slot: 1, id: "minecraft:book".into(), count: 1 },
                SlotItem { slot: 2, id: "minecraft:amethyst_cluster".into(), count: 1 },
            ],
            custom_name: None,
            skull: None,
            align_items_to_bottom: true,
        });
        let mesh_items = crate::mesher::mesh_chunk_binary(&w, 0, 0);
        let op_items = u32::from_le_bytes(mesh_items[16..20].try_into().unwrap());
        assert!(op_items > op_empty, "Shelf with 3 stored items must emit miniature 3D slot geometry ({} > {})", op_items, op_empty);

        // 2. Pillar 2: waterlogged=true translucent water layer in WebGL2 mesher & CPU raycaster
        let wl_stair = w.palette.get_or_insert("stone_brick_stairs[facing=north,half=bottom,waterlogged=true]");
        let wl_grate = w.palette.get_or_insert("waxed_oxidized_copper_grate[waterlogged=true]");
        assert!(w.palette.vis(wl_stair).is_waterlogged);
        assert!(w.palette.vis(wl_grate).is_waterlogged);
        w.set_id(4, 64, 2, wl_stair);
        w.set_id(5, 64, 2, wl_grate);
        let mesh_wl = crate::mesher::mesh_chunk_binary(&w, 0, 0);
        let tr_wl = u32::from_le_bytes(mesh_wl[20..24].try_into().unwrap());
        assert!(tr_wl > 0, "Waterlogged stairs & copper grate must emit translucent water overlay vertices (got {})", tr_wl);

        // 3. Pillar 3: Vanilla decorative entities via op_set_block_entity + Undo/Redo + OUR3 + MCA (1.20.1/1.21.11/26.3) + Litematic v7 + Schem v3
        let (be_rep, _) = crate::ops_geom::op_set_block_entity(
            &mut w,
            &json!({
                "entries": [
                    {
                        "x": 6, "y": 65, "z": 2,
                        "kind": "item_frame",
                        "facing": "south",
                        "item_id": "minecraft:filled_map",
                        "item_rotation": 2,
                        "map_id": 42,
                        "invisible": true,
                        "fixed": true
                    },
                    {
                        "x": 7, "y": 65, "z": 2,
                        "kind": "glow_item_frame",
                        "facing": "up",
                        "item_id": "minecraft:compass",
                        "item_rotation": 1
                    },
                    {
                        "x": 8, "y": 65, "z": 2,
                        "kind": "painting",
                        "facing": "south",
                        "variant": "minecraft:prairie_ride"
                    },
                    {
                        "x": 9, "y": 64, "z": 2,
                        "kind": "armor_stand",
                        "yaw": -90.0,
                        "small": true,
                        "show_arms": true,
                        "no_base_plate": true,
                        "equipment": {
                            "head": "minecraft:leather_helmet",
                            "mainhand": "minecraft:lantern"
                        }
                    }
                ]
            }),
        )
        .expect("spawn vanilla entities via op_set_block_entity");
        assert_eq!(be_rep["total_vanilla_entities"], 4);
        assert_eq!(w.vanilla_entities.len(), 4);

        // Verify atomic Undo/Redo on vanilla entities
        assert!(w.undo().is_some());
        assert_eq!(w.vanilla_entities.len(), 0, "Vanilla entities must undo atomically");
        assert!(w.redo().is_some());
        assert_eq!(w.vanilla_entities.len(), 4, "Vanilla entities must redo atomically");

        // OUR3 snapshot roundtrip
        let ovz = encode_world_ovz(&w).expect("encode OUR3");
        let mut w_ovz = World::new(&assets);
        decode_world_ovz(&mut w_ovz, &ovz).expect("decode OUR3");
        assert_eq!(w_ovz.vanilla_entities.len(), 4);
        assert!(w_ovz.block_entities.get(&(2, 64, 2)).unwrap().align_items_to_bottom);
        assert_eq!(w_ovz.vanilla_entities[0].map_id, Some(42));
        assert_eq!(w_ovz.vanilla_entities[2].variant.as_deref(), Some("minecraft:prairie_ride"));
        assert_eq!(
            w_ovz.vanilla_entities[3].equipment.get("head").map(|s| s.as_str()),
            Some("minecraft:leather_helmet")
        );

        // Multi-version Anvil MCA roundtrip (1.20.1 legacy ArmorItems/TileX/tag.map + 1.21.11 + 26.3!)
        for ver in [McVersion::V1_20_1, McVersion::V1_21_11, McVersion::V26_3] {
            let exp_dir = tmp.join(format!("mca_{}", ver.as_str()));
            let exp = export_world_mc12111(&w, &exp_dir, &assets, Some("V142Test"), Some(ver)).expect("export mca");
            assert_eq!(exp.vanilla_entities_written, 4);
            let mut imp_w = World::new(&assets);
            imp_w.set_mc_version(ver, false);
            let (imp_rep, _, _) = import_world_or_schem(&mut imp_w, Path::new(&exp.world_dir), &ImportOptions::default()).expect("import mca");
            assert_eq!(imp_rep.vanilla_entities_loaded, 4, "MC {} MCA roundtrip lost vanilla entities", ver.as_str());
            assert_eq!(imp_w.vanilla_entities.len(), 4);
            let frame = imp_w.vanilla_entities.iter().find(|e| e.kind == "item_frame").expect("item_frame");
            assert_eq!(frame.map_id, Some(42), "MC {} lost item_frame map_id", ver.as_str());
            assert!(frame.invisible && frame.fixed);
            let paint = imp_w.vanilla_entities.iter().find(|e| e.kind == "painting").expect("painting");
            assert_eq!(paint.variant.as_deref(), Some("minecraft:prairie_ride"));
            let stand = imp_w.vanilla_entities.iter().find(|e| e.kind == "armor_stand").expect("armor_stand");
            assert!(stand.small && stand.show_arms && stand.no_base_plate);
            assert_eq!(stand.equipment.get("head").map(|s| s.as_str()), Some("minecraft:leather_helmet"));
            assert_eq!(stand.equipment.get("mainhand").map(|s| s.as_str()), Some("minecraft:lantern"));
            if ver != McVersion::V1_20_1 {
                let sh_be = imp_w.block_entities.get(&(2, 64, 2)).expect("shelf BE");
                assert!(sh_be.align_items_to_bottom, "MC {} lost shelf align_items_to_bottom", ver.as_str());
                assert_eq!(sh_be.items.len(), 3);
            }
        }

        // Litematica v7 + Sponge v3 .schem roundtrip
        let lit = export_litematic_with_version(&w, None, &tmp, Some("v142_lit"), Some(McVersion::V1_21_11), Some(7)).expect("export litematic v7");
        assert_eq!(lit.vanilla_entities, 4);
        let lit_bytes = std::fs::read(&lit.path).unwrap();
        let mut w_lit = World::new(&assets);
        let (rep_lit, _, _) = import_schematic_bytes(&mut w_lit, &lit_bytes, "v142_lit.litematic", &ImportOptions::default()).expect("import litematic v7");
        assert_eq!(rep_lit.vanilla_entities_loaded, 4);
        assert_eq!(w_lit.vanilla_entities.len(), 4);

        let sch = export_schem_v3(&w, None, &tmp, Some("v142_sch"), Some(McVersion::V1_21_11)).expect("export schem v3");
        assert_eq!(sch.vanilla_entities, 4);
        let sch_bytes = std::fs::read(&sch.path).unwrap();
        let mut w_sch = World::new(&assets);
        let (rep_sch, _, _) = import_schematic_bytes(&mut w_sch, &sch_bytes, "v142_sch.schem", &ImportOptions::default()).expect("import schem v3");
        assert_eq!(rep_sch.vanilla_entities_loaded, 4);
        assert_eq!(w_sch.vanilla_entities.len(), 4);

        // 4. Pillar 4: Verify all 18 new MC 1.21.5-26.2 recipes load cleanly in builtin_details_pack.json!
        let all_details = crate::micro_details::all_detail_recipes_with_assets(Some(&assets), &tmp.join("lib"));
        assert!(all_details.len() >= 375, "Expected >=375 Level-2 micro-details (87 Rust + 288 JSON), got {}", all_details.len());
        for expected_id in [
            "shelf_recessed_wall_trim",
            "campfire_timber_boardwalk_deck",
            "waterlogged_stair_courtyard_rill",
            "waterlogged_copper_grate_drain",
            "copper_bulb_inverted_rod_lamp",
            "copper_golem_pedestal_niche",
            "piston_stem_bistro_table",
            "wildflower_leaf_litter_verge",
            "turtle_egg_nest_coastal_rock",
        ] {
            assert!(
                all_details.iter().any(|r| r.id == expected_id),
                "Missing v1.4.2 micro-detail recipe '{}'",
                expected_id
            );
        }

        // Ensure unused VanillaEntity / BTreeMap direct construction stays clean
        let _direct = VanillaEntity {
            id: "ve-direct".into(),
            kind: "item_frame".into(),
            pos: [0.5, 64.5, 0.03125],
            block_pos: Some([0, 64, 0]),
            facing: 3,
            rotation: [0.0, 0.0],
            item_id: Some("minecraft:book".into()),
            item_rotation: 0,
            map_id: None,
            variant: None,
            invisible: false,
            fixed: false,
            small: false,
            show_arms: false,
            no_base_plate: false,
            equipment: BTreeMap::new(),
            tag: String::new(),
        };

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
