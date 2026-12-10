use super::*;
use serde_json::json;
use std::sync::Arc;

#[test]
fn test_mcp_protocol_negotiation_and_manifest_neutrality() {
    assert_eq!(negotiate_protocol_version(Some("2024-11-05")), "2024-11-05");
    assert_eq!(negotiate_protocol_version(Some("2025-03-26")), "2025-03-26");
    assert_eq!(negotiate_protocol_version(Some("2025-06-18")), "2025-06-18");
    assert_eq!(negotiate_protocol_version(Some("2025-11-25")), "2025-11-25");
    assert_eq!(negotiate_protocol_version(Some("9999-01-01")), "2025-03-26");
    assert_eq!(negotiate_protocol_version(None), "2025-03-26");

    let tools = tools_manifest();
    let arr = tools.as_array().unwrap();
    assert_eq!(arr.len(), 51, "Exact 51 MCP tools invariant must hold");
    let serialized = tools.to_string().to_lowercase();
    assert!(
        !serialized.contains("antigravity"),
        "Tool manifest should stay client-neutral"
    );

    // Regression guard: ensure no tool or property description was truncated mid-sentence
    // and core builder APIs (Rhai, subvoxel, parametric roofs, study_cluster, real camera presets) stay documented.
    for tool in arr {
        let tname = tool["name"].as_str().unwrap_or("<unnamed>");
        let tdesc = tool["description"].as_str().unwrap_or("");
        assert!(
            !tdesc.is_empty() && !tdesc.ends_with('|'),
            "Broken tool description for {}",
            tname
        );
        if let Some(props) = tool["inputSchema"]["properties"].as_object() {
            for (pname, pdef) in props {
                if let Some(pdesc) = pdef.get("description").and_then(|v| v.as_str()) {
                    assert!(
                        !pdesc.ends_with('|') && !pdesc.ends_with('(') && !pdesc.ends_with(':'),
                        "Truncated property description at {}.{} -> {:?}",
                        tname,
                        pname,
                        pdesc
                    );
                    assert_eq!(
                        pdesc.matches('(').count(),
                        pdesc.matches(')').count(),
                        "Unbalanced parens in {}.{}",
                        tname,
                        pname
                    );
                }
            }
        }
    }
    let find_tool = |name: &str| arr.iter().find(|t| t["name"] == name).unwrap().to_string();
    let eval_doc = find_tool("ouranix_eval_sculpt");
    assert!(
        eval_doc.contains("set(")
            && eval_doc.contains("SUBVOXEL_SCALE")
            && eval_doc.contains("4x4x4")
    );
    let struct_doc = find_tool("ouranix_build_structure");
    assert!(
        struct_doc.contains("parametric_roof")
            && struct_doc.contains("macro_massing")
            && struct_doc.contains("east_asian_roof")
    );
    let cam_doc = find_tool("ouranix_capture_camera");
    assert!(
        cam_doc.contains("analyze_ref")
            && cam_doc.contains("closeups")
            && !cam_doc.contains("closeup_grid")
    );
}

#[test]
fn test_mcp_batch_and_standard_probe_methods() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async {
            let assets = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
            let tmp = std::env::temp_dir().join("ouranix_test_mcp_universal");
            let _ = std::fs::remove_dir_all(&tmp);
            let mods = Arc::new(crate::lock_order::ModsRwLock::new(crate::mods::ModRegistry::init(
                assets.clone(),
                tmp.join("mods"),
            )));
            let lib = Arc::new(crate::lock_order::LibraryRwLock::new(crate::library::AssetLibrary::init(
                tmp.join("library"),
                assets.clone(),
                None,
            )));
            let wf = crate::projects::WorkflowManager::init(assets.clone(), tmp.join("projects"), mods.clone());
            let st = Arc::new(AppState {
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
        tcp_part_ledger: Arc::new(crate::tcp_weak::TcpPartLedger::new()),
        capture_dedup: Arc::new(crate::mcp::CaptureDedupCache::new()),
        weak_ledger: Arc::new(crate::weak_mode::WeakLedger::new()),
        mutation_ledger: Arc::new(crate::mcp::MutationLedger::new()),
        auth_exchange: Arc::new(parking_lot::Mutex::new(
            crate::server::AuthExchangeStore::new(),
        )),
            });

            // 1. Batch JSON-RPC containing notification + initialize (2024-11-05) + resources/list + prompts/list + ping
            let batch = json!([
                { "jsonrpc": "2.0", "method": "notifications/initialized" },
                { "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2024-11-05" } },
                { "jsonrpc": "2.0", "id": 2, "method": "resources/list" },
                { "jsonrpc": "2.0", "id": 3, "method": "prompts/list" },
                { "jsonrpc": "2.0", "id": 4, "method": "resources/templates/list" },
                { "jsonrpc": "2.0", "id": 5, "method": "logging/setLevel", "params": { "level": "info" } },
                { "jsonrpc": "2.0", "id": 6, "method": "ping" }
            ]);
            let resp = handle_mcp_payload(st.clone(), batch, None).await.unwrap();
            let arr = resp.as_array().unwrap();
            assert_eq!(arr.len(), 6, "Notification must produce no response; 6 requests produce 6 responses");
            assert_eq!(arr[0]["result"]["protocolVersion"], "2024-11-05");
            assert_eq!(arr[1]["result"]["resources"], json!([]));
            assert_eq!(arr[2]["result"]["prompts"], json!([]));
            assert_eq!(arr[3]["result"]["resourceTemplates"], json!([]));
            assert!(arr[4].get("error").is_none());
            assert_eq!(arr[5]["result"], json!({}));

            // 2. Notification-only batch returns None (HTTP 202 Accepted)
            let notif_only = json!([
                { "jsonrpc": "2.0", "method": "notifications/initialized" },
                { "jsonrpc": "2.0", "method": "notifications/cancelled" }
            ]);
            assert!(handle_mcp_payload(st.clone(), notif_only, None).await.is_none());

            // 3. Live HTTP Streamable (/mcp) + Legacy SSE (/sse + /messages) transport roundtrip on ephemeral port 0!
            let app = crate::server::build_router(st.clone());
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let port = listener.local_addr().unwrap().port();
            let srv = tokio::spawn(async move {
                let _ = axum::serve(listener, app).await;
            });

            use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
            // 3a. GET /mcp discovery JSON
            {
                let mut s = tokio::net::TcpStream::connect(("127.0.0.1", port)).await.unwrap();
                s.write_all(format!("GET /mcp HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nConnection: close\r\n\r\n", port).as_bytes()).await.unwrap();
                let mut raw = Vec::new();
                s.read_to_end(&mut raw).await.unwrap();
                let txt = String::from_utf8_lossy(&raw);
                assert!(txt.contains("200 OK"), "GET /mcp discovery should return 200 OK, got: {}", txt);
                assert!(txt.contains("legacy_sse") && txt.contains("streamable_http"));
            }
            // 3b. POST /mcp initialize emits Mcp-Session-Id & MCP-Protocol-Version headers!
            {
                let body = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}"#;
                let mut s = tokio::net::TcpStream::connect(("127.0.0.1", port)).await.unwrap();
                let req = format!(
                    "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nContent-Type: application/json\r\nAccept: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    port, body.len(), body
                );
                s.write_all(req.as_bytes()).await.unwrap();
                let mut raw = Vec::new();
                s.read_to_end(&mut raw).await.unwrap();
                let txt = String::from_utf8_lossy(&raw);
                assert!(txt.contains("200 OK"));
                assert!(txt.to_lowercase().contains("mcp-session-id: ouranix-"), "Missing Mcp-Session-Id header: {}", txt);
                assert!(txt.to_lowercase().contains("mcp-protocol-version: 2025-06-18"), "Missing negotiated protocol header: {}", txt);
            }
            // 3c. Legacy SSE GET /sse -> receives `endpoint` -> POST /messages?sessionId=... -> receives `message` on SSE!
            {
                let sse_stream = tokio::net::TcpStream::connect(("127.0.0.1", port)).await.unwrap();
                let (r_half, mut w_half) = sse_stream.into_split();
                w_half.write_all(format!("GET /sse HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nAccept: text/event-stream\r\n\r\n", port).as_bytes()).await.unwrap();
                let mut br = BufReader::new(r_half);
                let mut endpoint_path = String::new();
                for _ in 0..30 {
                    let mut ln = String::new();
                    tokio::time::timeout(std::time::Duration::from_secs(3), br.read_line(&mut ln)).await.unwrap().unwrap();
                    if let Some(d) = ln.trim().strip_prefix("data:") {
                        let ep = d.trim();
                        if ep.starts_with("/messages?sessionId=") {
                            endpoint_path = ep.to_string();
                            break;
                        }
                    }
                }
                assert!(!endpoint_path.is_empty(), "GET /sse must emit endpoint event!");

                // POST ping to legacy /messages?sessionId=...
                let body = r#"{"jsonrpc":"2.0","id":77,"method":"ping"}"#;
                let mut post_s = tokio::net::TcpStream::connect(("127.0.0.1", port)).await.unwrap();
                let req = format!(
                    "POST {} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    endpoint_path, port, body.len(), body
                );
                post_s.write_all(req.as_bytes()).await.unwrap();
                let mut post_resp = Vec::new();
                post_s.read_to_end(&mut post_resp).await.unwrap();
                let post_txt = String::from_utf8_lossy(&post_resp);
                assert!(post_txt.contains("202 Accepted"), "POST /messages should return 202 Accepted, got: {}", post_txt);

                // Verify JSON-RPC response arrives on the SSE stream!
                let mut got_ping = false;
                for _ in 0..20 {
                    let mut ln = String::new();
                    tokio::time::timeout(std::time::Duration::from_secs(3), br.read_line(&mut ln)).await.unwrap().unwrap();
                    if ln.contains("\"id\":77") {
                        got_ping = true;
                        break;
                    }
                }
                assert!(got_ping, "Legacy SSE stream did not receive JSON-RPC response for id=77!");
            }

            srv.abort();
            let _ = std::fs::remove_dir_all(&tmp);
        });
}

#[test]
fn test_v114_self_healing_error_hints_and_capture_dedup() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async {
            let assets = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
            let tmp = std::env::temp_dir().join("ouranix_test_v114_dx_upgrades");
            let _ = std::fs::remove_dir_all(&tmp);
            let mods = Arc::new(crate::lock_order::ModsRwLock::new(crate::mods::ModRegistry::init(
                assets.clone(),
                tmp.join("mods"),
            )));
            let lib = Arc::new(crate::lock_order::LibraryRwLock::new(crate::library::AssetLibrary::init(
                tmp.join("library"),
                assets.clone(),
                None,
            )));
            let wf = crate::projects::WorkflowManager::init(assets.clone(), tmp.join("projects"), mods.clone());
            let st = Arc::new(AppState {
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
        tcp_part_ledger: Arc::new(crate::tcp_weak::TcpPartLedger::new()),
        capture_dedup: Arc::new(crate::mcp::CaptureDedupCache::new()),
        weak_ledger: Arc::new(crate::weak_mode::WeakLedger::new()),
        mutation_ledger: Arc::new(crate::mcp::MutationLedger::new()),
        auth_exchange: Arc::new(parking_lot::Mutex::new(
            crate::server::AuthExchangeStore::new(),
        )),
            });

            // 1. Unknown tool -> actionable suggestion
            let e_unk = execute_tool(st.clone(), "fill_box", &json!({}), None).await.unwrap_err();
            assert!(e_unk.contains("ouranix_fill_box"), "Should suggest ouranix_fill_box: {}", e_unk);
            let e_tree = execute_tool(st.clone(), "build_tree", &json!({}), None).await.unwrap_err();
            assert!(e_tree.contains("ouranix_build_structure") && e_tree.contains("tree"), "Got: {}", e_tree);

            // 2. Hallucinated fill_box min/max -> caught with copy-pasteable Example (instead of silent 1x1 at origin!)
            let e_box = execute_tool(
                st.clone(),
                "ouranix_fill_box",
                &json!({ "world_id": "dx_test", "min": [0, 64, 0], "max": [4, 68, 4], "material": "oak_planks" }),
                None,
            )
            .await
            .unwrap_err();
            assert!(e_box.contains("x0") && e_box.contains("Example:"), "Got: {}", e_box);

            // 3. Valid fill_box succeeds normally
            let ok_box = execute_tool(
                st.clone(),
                "ouranix_fill_box",
                &json!({ "world_id": "dx_test", "x0": -3, "y0": 64, "z0": -3, "x1": 3, "y1": 68, "z1": 3, "block": "stone_bricks" }),
                None,
            )
            .await
            .unwrap();
            assert!(ok_box["content"][0]["text"].as_str().unwrap().contains("\"ok\": true"));

            // 4. First capture returns real PNG; immediate identical repeat returns deduplicated JSON!
            let c1 = execute_tool(
                st.clone(),
                "ouranix_capture_camera",
                &json!({ "world_id": "dx_test", "preset": "auto", "width": 160, "height": 120 }),
                None,
            )
            .await
            .unwrap();
            assert_eq!(c1["content"][0]["type"], "image", "First capture must render real PNG");

            let c2 = execute_tool(
                st.clone(),
                "ouranix_capture_camera",
                &json!({ "world_id": "dx_test", "width": 120 + 40, "height": 120, "preset": "auto", "label": "second_try" }),
                None,
            )
            .await
            .unwrap();
            assert_eq!(c2["content"][0]["type"], "text", "Unchanged identical capture must deduplicate");
            assert!(c2["content"][0]["text"].as_str().unwrap().contains("\"deduplicated\": true"));

            // 5. force_render=true bypasses deduplication
            let c3 = execute_tool(
                st.clone(),
                "ouranix_capture_camera",
                &json!({ "world_id": "dx_test", "preset": "auto", "width": 160, "height": 120, "force_render": true }),
                None,
            )
            .await
            .unwrap();
            assert_eq!(c3["content"][0]["type"], "image", "force_render=true must return fresh PNG");

            // 6. Editing 1 block bumps world.revision -> automatically invalidates dedup cache!
            let _ = execute_tool(
                st.clone(),
                "ouranix_set_blocks",
                &json!({ "world_id": "dx_test", "blocks": [{ "x": 0, "y": 69, "z": 0, "block": "lantern" }] }),
                None,
            )
            .await
            .unwrap();
            let c4 = execute_tool(
                st.clone(),
                "ouranix_capture_camera",
                &json!({ "world_id": "dx_test", "preset": "auto", "width": 160, "height": 120 }),
                None,
            )
            .await
            .unwrap();
            assert_eq!(c4["content"][0]["type"], "image", "World edit must auto-invalidate render dedup cache");

            let _ = std::fs::remove_dir_all(&tmp);
        });
}

#[test]
fn test_v120_weak_profile_isolated_from_full_and_gates_export() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async {
            let assets = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
            let tmp = std::env::temp_dir().join("ouranix_test_v120_weak_profile");
            let _ = std::fs::remove_dir_all(&tmp);
            let mods = Arc::new(crate::lock_order::ModsRwLock::new(crate::mods::ModRegistry::init(
                assets.clone(),
                tmp.join("mods"),
            )));
            let lib = Arc::new(crate::lock_order::LibraryRwLock::new(crate::library::AssetLibrary::init(
                tmp.join("library"),
                assets.clone(),
                None,
            )));
            let wf = crate::projects::WorkflowManager::init(assets.clone(), tmp.join("projects"), mods.clone());
            let st = Arc::new(AppState {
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
        tcp_part_ledger: Arc::new(crate::tcp_weak::TcpPartLedger::new()),
        capture_dedup: Arc::new(crate::mcp::CaptureDedupCache::new()),
        weak_ledger: Arc::new(crate::weak_mode::WeakLedger::new()),
        mutation_ledger: Arc::new(crate::mcp::MutationLedger::new()),
        auth_exchange: Arc::new(parking_lot::Mutex::new(
            crate::server::AuthExchangeStore::new(),
        )),
            });

            // 1. Flagship Full profile still returns exact 51 tools & zero _weak_coach!
            let full_list = handle_mcp_payload_with_profile(
                st.clone(),
                json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list", "params": {} }),
                None,
                crate::weak_mode::McpProfile::Full,
            )
            .await
            .unwrap();
            assert_eq!(full_list["result"]["tools"].as_array().unwrap().len(), 51);

            // 2. Default Progressive profile returns 15 compact tools (14 core + ouranix_discover_tools, <24 KB)
            let prog_list = handle_mcp_payload_with_profile(
                st.clone(),
                json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {} }),
                None,
                crate::weak_mode::McpProfile::Progressive,
            )
            .await
            .unwrap();
            let prog_tools_arr = prog_list["result"]["tools"].as_array().unwrap();
            assert_eq!(prog_tools_arr.len(), 15);
            let prog_len = serde_json::to_string(&prog_list).unwrap().len();
            let full_len = serde_json::to_string(&full_list).unwrap().len();
            assert!(
                prog_len < full_len / 2,
                "Progressive schema ({prog_len} B) must stay under half of Full schema ({full_len} B)"
            );
            assert!(
                prog_tools_arr
                    .iter()
                    .any(|t| t["name"] == "ouranix_discover_tools"),
                "Progressive profile must expose ouranix_discover_tools"
            );

            // 3. Internal Pure-TCP craft-gated execution path (`McpProfile::Weak`) attaches `_weak_coach` AND blocks flat-box export!
            let r_box = execute_tool_with_profile(
                st.clone(),
                "ouranix_fill_box",
                &json!({ "world_id": "wk1", "x0": -6, "y0": 64, "z0": -6, "x1": 6, "y1": 74, "z1": 6, "block": "stone_bricks", "hollow": true }),
                None,
                crate::weak_mode::McpProfile::Weak,
            )
            .await
            .unwrap();
            assert!(r_box["content"][0]["text"].as_str().unwrap().contains("_weak_coach"));

            let r_exp_blocked = execute_tool_with_profile(
                st.clone(),
                "ouranix_export_world",
                &json!({ "world_id": "wk1", "format": "litematic", "name": "blocked_box" }),
                None,
                crate::weak_mode::McpProfile::Weak,
            )
            .await
            .unwrap();
            assert!(
                r_exp_blocked["content"][0]["text"].as_str().unwrap().contains("INCOMPLETE_CRAFT"),
                "Weak Mode must block flat-box export: {}",
                r_exp_blocked
            );

            // 4. Full profile export on same world is NEVER blocked (zero interference with flagship!)
            let r_exp_full = execute_tool_with_profile(
                st.clone(),
                "ouranix_export_world",
                &json!({ "world_id": "wk1", "format": "litematic", "name": "flagship_ok" }),
                None,
                crate::weak_mode::McpProfile::Full,
            )
            .await
            .unwrap();
            assert!(
                !r_exp_full["content"][0]["text"].as_str().unwrap().contains("INCOMPLETE_CRAFT"),
                "Flagship Full profile must never be blocked by Weak Mode gate!"
            );

            // 5. Completing all 6 Weak Mode stages -> audit_craft PASS -> export ALLOWED!
            let _ = execute_tool_with_profile(
                st.clone(),
                "ouranix_new_world",
                &json!({ "world_id": "wk2", "name": "WeakCastle" }),
                None,
                crate::weak_mode::McpProfile::Weak,
            )
            .await
            .unwrap();
            let _ = execute_tool_with_profile(
                st.clone(),
                "ouranix_sculpt_terrain",
                &json!({ "world_id": "wk2", "cx": 0, "cz": 0, "rx": 24, "rz": 24, "profile": "flat", "base_y": 63 }),
                None,
                crate::weak_mode::McpProfile::Weak,
            )
            .await
            .unwrap();
            let _ = execute_tool_with_profile(
                st.clone(),
                "ouranix_build_structure",
                &json!({ "world_id": "wk2", "part_id": "main_hall", "kind": "hall_box", "style": "medieval", "cx": 0, "y": 64, "cz": 0, "w": 15, "h": 13, "d": 13, "wall": "stone_bricks", "trim": "polished_andesite", "foundation": "deepslate_bricks" }),
                None,
                crate::weak_mode::McpProfile::Weak,
            )
            .await
            .unwrap();
            let _ = execute_tool_with_profile(
                st.clone(),
                "ouranix_replace_blocks",
                &json!({ "world_id": "wk2", "from": "stone_bricks", "to_palette": ["deepslate_bricks", "mossy_stone_bricks", "cracked_stone_bricks", "stone_bricks", "andesite"], "gradient_mode": "macro_tripartite", "only_exposed": true, "exclude_gravity": true, "bounds": [-12, 64, -12, 12, 82, 12] }),
                None,
                crate::weak_mode::McpProfile::Weak,
            )
            .await
            .unwrap();
            let _ = execute_tool_with_profile(
                st.clone(),
                "ouranix_build_structure",
                &json!({ "world_id": "wk2", "kind": "tree", "species": "oak", "x": -14, "y": 64, "z": 12, "h": 10 }),
                None,
                crate::weak_mode::McpProfile::Weak,
            )
            .await
            .unwrap();
            let _ = execute_tool_with_profile(
                st.clone(),
                "ouranix_resolve_world",
                &json!({ "world_id": "wk2" }),
                None,
                crate::weak_mode::McpProfile::Weak,
            )
            .await
            .unwrap();
            let _ = execute_tool_with_profile(
                st.clone(),
                "ouranix_inspect_region",
                &json!({ "world_id": "wk2", "mode": "audit_floating", "auto_remove_max_size": 12 }),
                None,
                crate::weak_mode::McpProfile::Weak,
            )
            .await
            .unwrap();
            let r_audit = execute_tool_with_profile(
                st.clone(),
                "ouranix_inspect_region",
                &json!({ "world_id": "wk2" }),
                None,
                crate::weak_mode::McpProfile::Weak,
            )
            .await
            .unwrap();
            assert!(
                r_audit["content"][0]["text"].as_str().unwrap().contains("\"verdict\": \"PASS\""),
                "6-stage weak build must PASS audit_craft: {}",
                r_audit
            );
            let r_exp_ok = execute_tool_with_profile(
                st.clone(),
                "ouranix_export_world",
                &json!({ "world_id": "wk2", "format": "litematic", "name": "weak_castle_ok" }),
                None,
                crate::weak_mode::McpProfile::Weak,
            )
            .await
            .unwrap();
            assert!(
                !r_exp_ok["content"][0]["text"].as_str().unwrap().contains("INCOMPLETE_CRAFT"),
                "Export must succeed once all 6 stages & audit_craft PASS: {}",
                r_exp_ok
            );

            let _ = std::fs::remove_dir_all(&tmp);
        });
}

#[test]
fn test_no_abba_deadlock_concurrent_library_save_and_paste_scatter() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async {
            let tmp = std::env::temp_dir().join(format!(
                "ouranix_abba_test_{}",
                crate::projects::now_unix()
            ));
            let assets = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
            let mods = Arc::new(crate::lock_order::ModsRwLock::new(crate::mods::ModRegistry::init(
                assets.clone(),
                tmp.join("mods"),
            )));
            let lib = Arc::new(crate::lock_order::LibraryRwLock::new(crate::library::AssetLibrary::init(
                tmp.join("library"),
                assets.clone(),
                None,
            )));
            let wf = crate::projects::WorkflowManager::init(assets.clone(), tmp.join("projects"), mods.clone());
            let st = Arc::new(AppState {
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
        tcp_part_ledger: Arc::new(crate::tcp_weak::TcpPartLedger::new()),
        capture_dedup: Arc::new(crate::mcp::CaptureDedupCache::new()),
        weak_ledger: Arc::new(crate::weak_mode::WeakLedger::new()),
        mutation_ledger: Arc::new(crate::mcp::MutationLedger::new()),
        auth_exchange: Arc::new(parking_lot::Mutex::new(
            crate::server::AuthExchangeStore::new(),
        )),
            });

            // Seed world with a small solid block and save initial asset so paste/scatter has a real target
            execute_tool(
                st.clone(),
                "ouranix_fill_box",
                &json!({ "world_id": "abba_w", "x0": 0, "y0": 64, "z0": 0, "x1": 3, "y1": 67, "z1": 3, "block": "stone_bricks" }),
                None,
            )
            .await
            .unwrap();
            execute_tool(
                st.clone(),
                "ouranix_template",
                &json!({ "world_id": "abba_w", "action": "save", "id": "abba_cube", "bounds": [0, 64, 0, 3, 67, 3] }),
                None,
            )
            .await
            .unwrap();

            // Hammer save (world.read -> drop -> library.write) AND paste (library.read -> world.write) concurrently!
            // Allow 45s headroom for 3-core macOS CI runners doing 24x APFS fsync + debug raycasts under full test load.
            let res = tokio::time::timeout(std::time::Duration::from_secs(45), async {
                let mut handles = Vec::new();
                for i in 0..8 {
                    let s1 = st.clone();
                    handles.push(tokio::spawn(async move {
                        let _ = execute_tool(
                            s1,
                            "ouranix_template",
                            &json!({ "world_id": "abba_w", "action": "save", "id": format!("abba_s_{}", i), "bounds": [0, 64, 0, 3, 67, 3] }),
                            None,
                        )
                        .await;
                    }));
                    let s2 = st.clone();
                    handles.push(tokio::spawn(async move {
                        let _ = execute_tool(
                            s2,
                            "ouranix_template",
                            &json!({ "world_id": "abba_w", "action": "paste", "id": "abba_cube", "x": 10 + i * 5, "y": 64, "z": 0 }),
                            None,
                        )
                        .await;
                    }));
                }
                for h in handles {
                    h.await.unwrap();
                }
            })
            .await;
            assert!(res.is_ok(), "Concurrent save + paste timed out (ABBA deadlock regression!)");
            let _ = std::fs::remove_dir_all(&tmp);
        });
}

#[test]
fn test_structured_mcp_error_codes_ring_buffer_and_recipe_recording() {
    tokio::runtime::Runtime::new()
        .unwrap()
        .block_on(async {
            let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
            let tmp = std::env::temp_dir().join(format!(
                "ouranix_mcp_structured_err_{}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&tmp);
            let mods = Arc::new(crate::lock_order::ModsRwLock::new(
                crate::mods::ModRegistry::init_with_auto_mc_jar(
                    assets.clone(),
                    tmp.join("mods"),
                    false,
                ),
            ));
            let lib = Arc::new(crate::lock_order::LibraryRwLock::new(
                crate::library::AssetLibrary::init(tmp.join("library"), assets.clone(), None),
            ));
            let workflows =
                crate::projects::WorkflowManager::init(assets.clone(), tmp.join("projects"), mods.clone());
            let st = Arc::new(AppState {
                workflows,
                mods,
                library: lib,
                prompt_perturb: Arc::new(parking_lot::RwLock::new(Default::default())),
                user_config: Arc::new(parking_lot::RwLock::new(Default::default())),
                config_path: tmp.join("ouranix_config.json"),
                sse_sessions: Arc::new(parking_lot::RwLock::new(Default::default())),
                studio_jobs: Arc::new(parking_lot::RwLock::new(Default::default())),
                assets_dir: assets,
                exports_dir: tmp.join("exports"),
                web_dir: std::path::PathBuf::new(),
                port: 0,
                tcp_port: 0,
                allow_remote: false,
                trusted_proxy: false,
                auth_token: None,
                audit_log: Arc::new(crate::audit_log::AuditLogger::noop()),
                http_inflight_sem: Arc::new(tokio::sync::Semaphore::new(64)),
                http_rate_limiter: Arc::new(parking_lot::Mutex::new(
                    crate::server::HttpRateLimiter::for_mode(false),
                )),
                tcp_part_ledger: Arc::new(crate::tcp_weak::TcpPartLedger::new()),
                capture_dedup: Arc::new(crate::mcp::CaptureDedupCache::new()),
                weak_ledger: Arc::new(crate::weak_mode::WeakLedger::new()),
        mutation_ledger: Arc::new(crate::mcp::MutationLedger::new()),
        auth_exchange: Arc::new(parking_lot::Mutex::new(
            crate::server::AuthExchangeStore::new(),
        )),
            });

            // 1. Missing required param -> structured {code, message, fix}
            let r_missing = handle_mcp_payload(
                st.clone(),
                json!({
                    "jsonrpc": "2.0",
                    "id": 1,
                    "method": "tools/call",
                    "params": { "name": "ouranix_fill_box", "arguments": { "block": "stone_bricks" } }
                }),
                None,
            )
            .await
            .unwrap();
            assert_eq!(r_missing["result"]["isError"], true);
            assert_eq!(r_missing["result"]["error"]["code"], "MISSING_REQUIRED_PARAM");
            assert!(!r_missing["result"]["error"]["fix"].as_str().unwrap_or("").is_empty());
            let txt_json: Value =
                serde_json::from_str(r_missing["result"]["content"][0]["text"].as_str().unwrap())
                    .unwrap();
            assert_eq!(txt_json["code"], "MISSING_REQUIRED_PARAM");
            assert_eq!(txt_json["ok"], false);

            // 2. Unknown tool -> JSON-RPC -32602 + structured error.data
            let r_unk = handle_mcp_payload(
                st.clone(),
                json!({
                    "jsonrpc": "2.0",
                    "id": 2,
                    "method": "tools/call",
                    "params": { "name": "ouranix_totally_fake", "arguments": {} }
                }),
                None,
            )
            .await
            .unwrap();
            assert_eq!(r_unk["error"]["code"], -32602);
            assert_eq!(r_unk["error"]["data"]["code"], "UNKNOWN_TOOL");

            // 3. Unresolved @part.anchor -> AT_REF_UNRESOLVED
            let r_ref = handle_mcp_payload(
                st.clone(),
                json!({
                    "jsonrpc": "2.0",
                    "id": 3,
                    "method": "tools/call",
                    "params": {
                        "name": "ouranix_build_structure",
                        "arguments": { "kind": "plinth", "cx": 0, "y": "@missing_part.top_y", "cz": 0, "rx": 4, "rz": 4, "h": 2 }
                    }
                }),
                None,
            )
            .await
            .unwrap();
            assert_eq!(r_ref["result"]["isError"], true);
            assert_eq!(r_ref["result"]["error"]["code"], "AT_REF_UNRESOLVED");

            // 4. Successful build call -> captured in ring buffer AND recorded into recipe steps
            let r_ok = handle_mcp_payload(
                st.clone(),
                json!({
                    "jsonrpc": "2.0",
                    "id": 4,
                    "method": "tools/call",
                    "params": {
                        "name": "ouranix_fill_box",
                        "arguments": { "x0": 0, "y0": 64, "z0": 0, "x1": 2, "y1": 65, "z1": 2, "block": "stone_bricks" }
                    }
                }),
                None,
            )
            .await
            .unwrap();
            assert!(r_ok["result"].get("isError").is_none());

            let calls = st.audit_log.recent_tool_calls();
            assert_eq!(calls.len(), 4);
            assert_eq!(calls[0].error_code.as_deref(), Some("MISSING_REQUIRED_PARAM"));
            assert_eq!(calls[1].error_code.as_deref(), Some("UNKNOWN_TOOL"));
            assert_eq!(calls[2].error_code.as_deref(), Some("AT_REF_UNRESOLVED"));
            assert!(calls[3].ok);
            assert!(calls[3].error_code.is_none());

            let wf = st.workflows.get_or_create(None, None);
            let steps = wf.snapshot_recipe_steps();
            assert_eq!(steps.len(), 1);
            assert_eq!(steps[0].tool.as_deref(), Some("ouranix_fill_box"));

            // 5. End-to-end `ouranix_design_choice` (draft -> ask -> answer -> duplicate conflict -> list)
            let _ = handle_mcp_payload(
                st.clone(),
                json!({
                    "jsonrpc": "2.0", "id": 50, "method": "tools/call",
                    "params": {
                        "name": "ouranix_build_structure",
                        "arguments": {
                            "kind": "hall_box", "part_id": "hall",
                            "cx": 0, "y": 64, "cz": 0, "w": 13, "h": 9, "d": 11,
                            "wall": "bricks", "trim": "spruce_planks", "porch_side": "south"
                        }
                    }
                }),
                None,
            )
            .await
            .unwrap();

            let r_draft = handle_mcp_payload(
                st.clone(),
                json!({
                    "jsonrpc": "2.0", "id": 51, "method": "tools/call",
                    "params": {
                        "name": "ouranix_design_choice",
                        "arguments": {
                            "action": "draft",
                            "group": "mcp_roof_test",
                            "count": 3,
                            "axes": ["roof_profile"],
                            "render_thumbs": false,
                            "spec": {
                                "kind": "parametric_roof",
                                "cx": 0, "y": "@hall.roof_y", "cz": 0,
                                "w": 15, "d": 13, "h": 6,
                                "roof": "deepslate_tiles", "trim": "spruce_planks"
                            }
                        }
                    }
                }),
                None,
            )
            .await
            .unwrap();
            assert!(r_draft["result"].get("isError").is_none(), "draft failed: {}", r_draft);
            let draft_txt = r_draft["result"]["content"][0]["text"].as_str().unwrap();
            assert!(!draft_txt.contains("data:image/"), "Default draft receipt must not inline base64 images");
            let draft_json: Value = serde_json::from_str(draft_txt).unwrap();
            assert_eq!(draft_json["count"], 3);

            let r_ask = handle_mcp_payload(
                st.clone(),
                json!({
                    "jsonrpc": "2.0", "id": 52, "method": "tools/call",
                    "params": {
                        "name": "ouranix_design_choice",
                        "arguments": {
                            "action": "ask",
                            "group": "mcp_roof_test",
                            "prompt": "屋顶轮廓选哪一种？"
                        }
                    }
                }),
                None,
            )
            .await
            .unwrap();
            let ask_json: Value =
                serde_json::from_str(r_ask["result"]["content"][0]["text"].as_str().unwrap())
                    .unwrap();
            assert_eq!(ask_json["fallback"], json!(true));
            let dec_id = ask_json["decision_id"].as_str().unwrap().to_string();

            let r_ans = handle_mcp_payload(
                st.clone(),
                json!({
                    "jsonrpc": "2.0", "id": 53, "method": "tools/call",
                    "params": {
                        "name": "ouranix_design_choice",
                        "arguments": {
                            "action": "answer",
                            "decision_id": dec_id,
                            "choice": 2,
                            "by": "human_chat",
                            "reason": "更喜欢直坡硬朗轮廓"
                        }
                    }
                }),
                None,
            )
            .await
            .unwrap();
            let ans_json: Value =
                serde_json::from_str(r_ans["result"]["content"][0]["text"].as_str().unwrap())
                    .unwrap();
            assert_eq!(ans_json["status"], "answered");
            assert_eq!(ans_json["chosen_index"], 2);
            assert!(ans_json["audit_after"].get("verdict").is_some());

            // Second answer MUST fail idempotently with DECISION_ALREADY_ANSWERED
            let r_dup = handle_mcp_payload(
                st.clone(),
                json!({
                    "jsonrpc": "2.0", "id": 54, "method": "tools/call",
                    "params": {
                        "name": "ouranix_design_choice",
                        "arguments": {
                            "action": "answer",
                            "decision_id": dec_id,
                            "choice": 1,
                            "by": "human_studio"
                        }
                    }
                }),
                None,
            )
            .await
            .unwrap();
            assert_eq!(r_dup["result"]["isError"], true);
            assert_eq!(r_dup["result"]["error"]["code"], "DECISION_ALREADY_ANSWERED");

            let _ = std::fs::remove_dir_all(&tmp);
        });
}

#[test]
fn test_mcp_atomic_audit_include_preview_and_unnamed_write_warning() {
    tokio::runtime::Runtime::new()
        .expect("tokio runtime")
        .block_on(async {
            let (st, tmp) = crate::server::make_test_app_state("mcp_atomic_audit_warn");

            // 1. Writing >= 64 architectural blocks WITHOUT `part_id` must emit `unnamed_write_warning`!
            let r_fill = handle_mcp_payload(
                st.clone(),
                json!({
                    "jsonrpc": "2.0", "id": 60, "method": "tools/call",
                    "params": {
                        "name": "ouranix_fill_box",
                        "arguments": {
                            "world_id": "atomic_w",
                            "x0": 0, "y0": 64, "z0": 0,
                            "x1": 4, "y1": 68, "z1": 4,
                            "block": "stone_bricks"
                        }
                    }
                }),
                None,
            )
            .await
            .unwrap();
            let fill_json: Value =
                serde_json::from_str(r_fill["result"]["content"][0]["text"].as_str().unwrap())
                    .unwrap();
            assert!(
                fill_json["unnamed_write_warning"]
                    .as_str()
                    .map(|s| s.contains("part_id"))
                    .unwrap_or(false),
                "Large unnamed write must warn about part_id: {}",
                fill_json
            );

            // 2. Named write registers part_id cleanly without warning
            let r_named = handle_mcp_payload(
                st.clone(),
                json!({
                    "jsonrpc": "2.0", "id": 61, "method": "tools/call",
                    "params": {
                        "name": "ouranix_fill_box",
                        "arguments": {
                            "world_id": "atomic_w",
                            "part_id": "tower_base",
                            "x0": 6, "y0": 64, "z0": 0,
                            "x1": 10, "y1": 68, "z1": 4,
                            "block": "deepslate_bricks"
                        }
                    }
                }),
                None,
            )
            .await
            .unwrap();
            let named_json: Value =
                serde_json::from_str(r_named["result"]["content"][0]["text"].as_str().unwrap())
                    .unwrap();
            assert!(
                named_json.get("unnamed_write_warning").is_none(),
                "Named write must not emit unnamed_write_warning: {}",
                named_json
            );

            // 3. Atomic `ouranix_inspect_region(mode="audit_craft", include_preview=true)` returns [image, text]
            //    with identical world_id/world_rev/parts_count across audit and preview!
            let r_aud = handle_mcp_payload(
                st.clone(),
                json!({
                    "jsonrpc": "2.0", "id": 62, "method": "tools/call",
                    "params": {
                        "name": "ouranix_inspect_region",
                        "arguments": {
                            "world_id": "atomic_w",
                            "mode": "audit_craft",
                            "include_preview": true,
                            "preview_mode": "parts_color",
                            "preview_preset": "front_right"
                        }
                    }
                }),
                None,
            )
            .await
            .unwrap();
            let aud_content = r_aud["result"]["content"].as_array().unwrap();
            assert_eq!(
                aud_content.len(),
                2,
                "include_preview=true must return [image, text]"
            );
            assert_eq!(aud_content[0]["type"], "image");
            let aud_json: Value =
                serde_json::from_str(aud_content[1]["text"].as_str().unwrap()).unwrap();
            assert_eq!(aud_json["world_id"], "atomic_w");
            assert_eq!(aud_json["snapshot_consistent"], true);
            assert_eq!(aud_json["parts_count"], 1);
            assert_eq!(aud_json["preview"]["world_id"], "atomic_w");
            assert_eq!(aud_json["preview"]["world_rev"], aud_json["world_rev"]);

            // 4. Atomic `ouranix_capture_camera(include_audit=true)` returns [image, text] with embedded matching audit_craft!
            let r_cam = handle_mcp_payload(
                st.clone(),
                json!({
                    "jsonrpc": "2.0", "id": 63, "method": "tools/call",
                    "params": {
                        "name": "ouranix_capture_camera",
                        "arguments": {
                            "world_id": "atomic_w",
                            "preset": "front_right",
                            "width": 320,
                            "height": 180,
                            "include_audit": true
                        }
                    }
                }),
                None,
            )
            .await
            .unwrap();
            let cam_content = r_cam["result"]["content"].as_array().unwrap();
            assert_eq!(cam_content.len(), 2);
            assert_eq!(cam_content[0]["type"], "image");
            let cam_json: Value =
                serde_json::from_str(cam_content[1]["text"].as_str().unwrap()).unwrap();
            assert_eq!(cam_json["world_id"], "atomic_w");
            assert_eq!(cam_json["snapshot_consistent"], true);
            assert_eq!(cam_json["audit_craft"]["world_id"], "atomic_w");
            assert_eq!(cam_json["audit_craft"]["world_rev"], cam_json["world_rev"]);
            assert_eq!(cam_json["audit_craft"]["parts_count"], 1);

            let _ = std::fs::remove_dir_all(&tmp);
        });
}

#[test]
fn test_appeal_audit_blocks_agent_self_approval_and_requires_studio_one_time_token() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async {
        let (st, tmp) = crate::server::make_test_app_state("appeal_security_gate");
        let wid = "appeal_sec_w";

        // Build a minimal named structure with an intentional blocking floating cluster so audit_craft fails
        let _ = handle_mcp_payload(
            st.clone(),
            json!({
                "jsonrpc": "2.0", "id": 1, "method": "tools/call",
                "params": {
                    "name": "ouranix_build_structure",
                    "arguments": {
                        "world_id": wid, "part_id": "base_hall", "kind": "hall_box",
                        "cx": 0, "y": 64, "cz": 0, "w": 11, "h": 7, "d": 11,
                        "wall": "stone_bricks", "trim": "polished_andesite", "foundation": "deepslate_bricks",
                        "preset": "livable"
                    }
                }
            }),
            None,
        )
        .await
        .unwrap();
        let _ = handle_mcp_payload(
            st.clone(),
            json!({
                "jsonrpc": "2.0", "id": 2, "method": "tools/call",
                "params": {
                    "name": "ouranix_set_blocks",
                    "arguments": {
                        "world_id": wid,
                        "blocks": [{"x": 0, "y": 82, "z": 0, "block": "stone_bricks"}]
                    }
                }
            }),
            None,
        )
        .await
        .unwrap();

        // Create 2 valid multiview PNG evidence files
        let mut fake_png = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        fake_png.extend_from_slice(&vec![0u8; 256]);
        let p_front = tmp.join("view_front.png");
        let p_back = tmp.join("view_back.png");
        std::fs::write(&p_front, &fake_png).unwrap();
        std::fs::write(&p_back, &fake_png).unwrap();

        // 1. Agent submits appeal request -> succeeds & creates pending Studio review (NO token leaked!)
        let req_resp = handle_mcp_payload(
            st.clone(),
            json!({
                "jsonrpc": "2.0", "id": 3, "method": "tools/call",
                "params": {
                    "name": "ouranix_inspect_region",
                    "arguments": {
                        "world_id": wid,
                        "mode": "appeal_audit",
                        "action": "request",
                        "defect_codes": ["FLOATING_BLOCKS"],
                        "evidence_views": [
                            p_front.to_string_lossy(),
                            p_back.to_string_lossy()
                        ],
                        "rationale": "Intentional floating emblem inspected from front and back views."
                    }
                }
            }),
            None,
        )
        .await
        .unwrap();
        let req_txt = req_resp["result"]["content"][0]["text"].as_str().unwrap();
        assert!(!req_txt.contains("apr_"), "Request must NEVER mint or expose approval_token");
        let req_j: Value = serde_json::from_str(req_txt).unwrap();
        assert_eq!(req_j["ok"], true);
        let dec_id = req_j["decision_id"].as_str().unwrap().to_string();

        // 2. REGRESSION: Agent directly calling resolve with `human_confirmed=true` MUST FAIL!
        let self_approve = handle_mcp_payload(
            st.clone(),
            json!({
                "jsonrpc": "2.0", "id": 4, "method": "tools/call",
                "params": {
                    "name": "ouranix_inspect_region",
                    "arguments": {
                        "world_id": wid,
                        "mode": "appeal_audit",
                        "action": "resolve",
                        "decision_id": dec_id,
                        "decision": "approve",
                        "human_confirmed": true,
                        "reviewer_note": "Agent claiming human said yes"
                    }
                }
            }),
            None,
        )
        .await
        .unwrap();
        assert_eq!(
            self_approve["result"]["isError"],
            json!(true),
            "Agent self-approval with human_confirmed=true MUST fail: {}",
            self_approve
        );
        let self_txt = self_approve["result"]["content"][0]["text"].as_str().unwrap();
        assert!(
            self_txt.contains("APPROVAL_TOKEN_REQUIRED"),
            "Expected APPROVAL_TOKEN_REQUIRED, got: {}",
            self_txt
        );

        // 3. REGRESSION: Agent attempting to answer appeal via `ouranix_design_choice(action="answer")` MUST FAIL!
        let dc_bypass = handle_mcp_payload(
            st.clone(),
            json!({
                "jsonrpc": "2.0", "id": 5, "method": "tools/call",
                "params": {
                    "name": "ouranix_design_choice",
                    "arguments": {
                        "action": "answer",
                        "decision_id": dec_id,
                        "variant_id": "audit_appeal:approve",
                        "by": "human_chat"
                    }
                }
            }),
            None,
        )
        .await
        .unwrap();
        assert_eq!(
            dc_bypass["result"]["isError"],
            json!(true),
            "MCP design_choice(answer) must NOT approve audit appeals: {}",
            dc_bypass
        );
        assert!(
            dc_bypass["result"]["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("STUDIO_HUMAN_APPROVAL_REQUIRED")
        );

        // 4. REGRESSION: Agent forging an approval_token before Studio click MUST FAIL!
        let forged = handle_mcp_payload(
            st.clone(),
            json!({
                "jsonrpc": "2.0", "id": 6, "method": "tools/call",
                "params": {
                    "name": "ouranix_inspect_region",
                    "arguments": {
                        "world_id": wid,
                        "mode": "appeal_audit",
                        "action": "resolve",
                        "decision_id": dec_id,
                        "decision": "approve",
                        "approval_token": "apr_00000000000000000000000000000000"
                    }
                }
            }),
            None,
        )
        .await
        .unwrap();
        assert_eq!(forged["result"]["isError"], json!(true));
        assert!(
            forged["result"]["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("APPROVAL_TOKEN_NOT_ISSUED")
        );

        // 5. Human clicks Approve in Studio UI (`from_studio_ui = true`) -> mints one-time approval_token!
        let (_rec, studio_resp) = crate::decisions::run_answer_decision(
            st.clone(),
            &dec_id,
            None,
            Some("audit_appeal:approve"),
            "human_studio",
            Some("Verified multiview in Studio".into()),
            false,
            true,
        )
        .await
        .expect("Studio human approval must succeed");
        assert_eq!(studio_resp["action"], "approval_token_issued");
        let minted_token = studio_resp["approval_token"]
            .as_str()
            .expect("minted approval_token")
            .to_string();
        assert!(minted_token.starts_with("apr_") && minted_token.len() >= 36);

        // Wrong token AFTER Studio minting still fails with INVALID_APPROVAL_TOKEN
        let wrong_tok = handle_mcp_payload(
            st.clone(),
            json!({
                "jsonrpc": "2.0", "id": 7, "method": "tools/call",
                "params": {
                    "name": "ouranix_inspect_region",
                    "arguments": {
                        "world_id": wid,
                        "mode": "appeal_audit",
                        "action": "resolve",
                        "decision_id": dec_id,
                        "decision": "approve",
                        "approval_token": "apr_wrong_token"
                    }
                }
            }),
            None,
        )
        .await
        .unwrap();
        assert_eq!(wrong_tok["result"]["isError"], json!(true));
        assert!(
            wrong_tok["result"]["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("INVALID_APPROVAL_TOKEN")
        );

        // 6. Valid one-time token redeems and activates waiver pinned to current world.revision!
        let ok_res = handle_mcp_payload(
            st.clone(),
            json!({
                "jsonrpc": "2.0", "id": 8, "method": "tools/call",
                "params": {
                    "name": "ouranix_inspect_region",
                    "arguments": {
                        "world_id": wid,
                        "mode": "appeal_audit",
                        "action": "resolve",
                        "decision_id": dec_id,
                        "decision": "approve",
                        "approval_token": minted_token
                    }
                }
            }),
            None,
        )
        .await
        .unwrap();
        assert_ne!(ok_res["result"]["isError"], json!(true), "{}", ok_res);
        let ok_j: Value =
            serde_json::from_str(ok_res["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(ok_j["token_redeemed"], true);
        assert_eq!(ok_j["audit_after"]["waiver_active"], true);

        // 7. Replaying the exact same one-time token MUST FAIL (APPROVAL_TOKEN_CONSUMED)!
        let replay = handle_mcp_payload(
            st.clone(),
            json!({
                "jsonrpc": "2.0", "id": 9, "method": "tools/call",
                "params": {
                    "name": "ouranix_inspect_region",
                    "arguments": {
                        "world_id": wid,
                        "mode": "appeal_audit",
                        "action": "resolve",
                        "decision_id": dec_id,
                        "decision": "approve",
                        "approval_token": minted_token
                    }
                }
            }),
            None,
        )
        .await
        .unwrap();
        assert_eq!(replay["result"]["isError"], json!(true));
        assert!(
            replay["result"]["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("APPROVAL_TOKEN_CONSUMED")
        );

        let _ = std::fs::remove_dir_all(&tmp);
    });
}
