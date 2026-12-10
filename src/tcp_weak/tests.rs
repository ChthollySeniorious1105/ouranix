use super::*;
use crate::library::AssetLibrary;
use crate::mods::ModRegistry;
use crate::projects::WorkflowManager;
use crate::server::OuranixUserConfig;
use parking_lot::RwLock;
use std::path::PathBuf;

fn make_test_state() -> Arc<AppState> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let assets = root.join("assets");
    let tmp = std::env::temp_dir().join(format!("ouranix_tcp_test_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let _ = std::fs::create_dir_all(&tmp);
    let mods = Arc::new(crate::lock_order::ModsRwLock::new(ModRegistry::init(
        assets.clone(),
        tmp.join("mods"),
    )));
    let library = Arc::new(crate::lock_order::LibraryRwLock::new(AssetLibrary::init(
        tmp.join("library"),
        assets.clone(),
        None,
    )));
    let workflows = WorkflowManager::init(assets.clone(), tmp.join("projects"), mods.clone());
    Arc::new(AppState {
        workflows,
        mods,
        library,
        prompt_perturb: Arc::new(RwLock::new(
            crate::micro_details::PromptPerturbConfig::default(),
        )),
        user_config: Arc::new(RwLock::new(OuranixUserConfig::default())),
        config_path: tmp.join("config.json"),
        sse_sessions: Arc::new(RwLock::new(HashMap::new())),
        studio_jobs: Arc::new(RwLock::new(HashMap::new())),
        assets_dir: assets,
        exports_dir: tmp.join("exports"),
        web_dir: root.join("web"),
        port: 7860,
        tcp_port: 7861,
        allow_remote: false,
        trusted_proxy: false,
        auth_token: None,
        audit_log: Arc::new(crate::audit_log::AuditLogger::noop()),
        http_inflight_sem: Arc::new(tokio::sync::Semaphore::new(
            crate::server::DEFAULT_HTTP_MAX_CONCURRENT,
        )),
        http_rate_limiter: Arc::new(parking_lot::Mutex::new(
            crate::server::HttpRateLimiter::for_mode(false),
        )),
        tcp_part_ledger: Arc::new(TcpPartLedger::new()),
        capture_dedup: Arc::new(crate::mcp::CaptureDedupCache::new()),
        weak_ledger: Arc::new(crate::weak_mode::WeakLedger::new()),
        mutation_ledger: Arc::new(crate::mcp::MutationLedger::new()),
        auth_exchange: Arc::new(parking_lot::Mutex::new(
            crate::server::AuthExchangeStore::new(),
        )),
    })
}

#[tokio::test]
async fn test_v122_tcp_weak_socket_anchors_pipe_measure_parts_color_and_auto_repair() {
    let state = make_test_state();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let srv_state = state.clone();
    let srv = tokio::spawn(async move {
        if let Ok((stream, _)) = listener.accept().await {
            handle_tcp_connection(srv_state, stream).await;
        }
    });

    let stream = TcpStream::connect(addr).await.unwrap();
    let (r, mut w) = stream.into_split();
    let mut lines = BufReader::new(r).lines();

    async fn send(
        w: &mut tokio::net::tcp::OwnedWriteHalf,
        lines: &mut tokio::io::Lines<BufReader<tokio::net::tcp::OwnedReadHalf>>,
        req: Value,
    ) -> Value {
        let line = format!("{}\n", req);
        w.write_all(line.as_bytes()).await.unwrap();
        w.flush().await.unwrap();
        let resp = lines.next_line().await.unwrap().unwrap();
        serde_json::from_str(&resp).unwrap()
    }

    // 1. Ping + lazy catalog + did_you_mean on typo
    let p = send(&mut w, &mut lines, json!({"id": 1, "op": "ping"})).await;
    assert_eq!(p["contract"], "receipt.v2");
    assert_eq!(p["verdict"], "pass");

    let cat = send(
        &mut w,
        &mut lines,
        json!({"id": 2, "op": "catalog", "args": {"family": "structure"}}),
    )
    .await;
    assert_eq!(cat["verdict"], "pass");
    assert_eq!(cat["data"]["family"], "structure");

    let bad = send(&mut w, &mut lines, json!({"id": 3, "op": "buid_structur"})).await;
    assert_eq!(bad["verdict"], "fail");
    assert_eq!(bad["top_defects"][0]["did_you_mean"], "build_structure");

    // 2. New world + pipe using `@hall.roof_y` exact spatial anchor interpolation!
    let nw = send(
        &mut w,
        &mut lines,
        json!({"id": 4, "world": "tcp_demo", "op": "new_world", "args": {"name": "tcp_demo"}}),
    )
    .await;
    assert_eq!(nw["verdict"], "pass");

    let pipe_res = send(&mut w, &mut lines, json!({
        "id": 5,
        "op": "pipe",
        "steps": [
            {
                "op": "sculpt_terrain",
                "part_id": "site",
                "args": {"cx": 0, "cz": 0, "rx": 24, "rz": 24, "profile": "flat", "base_y": 64, "center_plaza_r": 20, "center_plaza_y": 64}
            },
            {
                "op": "build_structure",
                "part_id": "hall",
                "args": {"kind": "hall_box", "cx": 0, "y": 64, "cz": 0, "w": 12, "h": 7, "d": 10, "wall": "bricks", "trim": "deepslate_bricks", "foundation": "stone_bricks"}
            },
            {
                "op": "build_structure",
                "part_id": "roof",
                "args": {"kind": "roof_gable", "cx": 0, "y": "@hall.roof_y", "cz": 0, "w": 14, "d": 12, "h": 6, "block": "deepslate_tiles"}
            }
        ]
    })).await;
    assert_eq!(pipe_res["verdict"], "pass", "pipe failed: {}", pipe_res);
    assert_eq!(pipe_res["data"]["steps_completed"], 3);
    let roof_part = &pipe_res["part"];
    assert_eq!(roof_part["id"], "roof");
    assert!(roof_part["base_y"].as_i64().unwrap() >= 70);

    // 3. Spatial parts ledger + measure_parts
    let mp = send(&mut w, &mut lines, json!({"id": 6, "op": "measure_parts"})).await;
    assert_eq!(mp["data"]["parts_count"], 3);
    assert!(mp["data"]["counts"]["contact"].as_u64().unwrap() >= 2);

    // 4. `see` with `parts_color` diagnostic mode + frame dedup check!
    let pv1 = send(
        &mut w,
        &mut lines,
        json!({"id": 7, "op": "see", "args": {"mode": "parts_color", "width": 320, "height": 180}}),
    )
    .await;
    assert_eq!(pv1["verdict"], "pass");
    assert_eq!(pv1["preview"]["mode"], "parts_color");
    assert_eq!(pv1["preview"]["deduped"], false);
    assert_eq!(pv1["preview"]["legend"].as_array().unwrap().len(), 3);
    assert!(std::path::Path::new(pv1["preview"]["path"].as_str().unwrap()).exists());

    let pv2 = send(
        &mut w,
        &mut lines,
        json!({"id": 8, "op": "see", "args": {"mode": "parts_color", "width": 320, "height": 180}}),
    )
    .await;
    assert_eq!(pv2["preview"]["deduped"], true);

    // 5. txn_mark + stray floating debris + auto_repair + txn_revert
    let mk = send(
        &mut w,
        &mut lines,
        json!({"id": 9, "op": "txn_mark", "args": {"label": "clean_shell"}}),
    )
    .await;
    assert_eq!(mk["verdict"], "pass");
    let _ = send(&mut w, &mut lines, json!({"id": 10, "op": "set_blocks", "args": {"blocks": [{"x": 0, "y": 95, "z": 0, "block": "stone"}]}})).await;
    let ar = send(
        &mut w,
        &mut lines,
        json!({"id": 11, "op": "auto_repair", "args": {"dry_run": false, "max_float_size": 4}}),
    )
    .await;
    assert!(ar["data"]["before"]["floating_clusters"].as_u64().unwrap() >= 1);
    assert_eq!(
        ar["data"]["after"]["floating_clusters"].as_u64().unwrap(),
        0
    );
    let rv = send(
        &mut w,
        &mut lines,
        json!({"id": 12, "op": "txn_revert", "args": {"label": "clean_shell"}}),
    )
    .await;
    assert_eq!(rv["verdict"], "pass");

    // 6. v1.2.3 Alive Silhouette Super-Ops: palette_harmony + sculpt_stream + soften_edges + audit_craft ASCII skyline!
    let ph = send(&mut w, &mut lines, json!({"id": 13, "op": "palette_harmony", "args": {"anchor": "#8C5A3C", "harmony": "analogous"}})).await;
    assert_eq!(ph["verdict"], "pass", "palette_harmony failed: {}", ph);
    assert_eq!(ph["data"]["wall_ramp"].as_array().unwrap().len(), 3);

    let st = send(&mut w, &mut lines, json!({"id": 14, "op": "sculpt_stream", "part_id": "brook", "args": {"points": [[-16, 12], [-4, 15], [10, 11], [18, 14]], "width": 3.5, "depth": 2}})).await;
    assert_eq!(st["verdict"], "pass", "sculpt_stream failed: {}", st);
    assert!(st["data"]["water_voxels"].as_u64().unwrap() > 20);
    assert!(
        st["data"]["shallow_shelf_voxels"].as_u64().unwrap_or(0) > 0,
        "Expected shallow littoral shelf along stream banks: {}",
        st["data"]
    );
    assert!(
        st["data"]["transition_voxels"].as_u64().unwrap_or(0) > 0,
        "Expected outer bank-to-grass transition collar: {}",
        st["data"]
    );

    let se = send(&mut w, &mut lines, json!({"id": 15, "op": "soften_edges", "part_id": "soft", "args": {"foliage": ["oak_leaves[persistent=true]", "moss_carpet", "fern"], "density": 0.65}})).await;
    assert_eq!(se["verdict"], "pass", "soften_edges failed: {}", se);
    assert!(se["data"]["foliage_placed"].as_u64().unwrap() > 0);
    assert!(
        se["data"]["clusters_created"].as_u64().unwrap_or(0) >= 1,
        "Expected Poisson botanical clusters: {}",
        se["data"]
    );
    assert!(
        se["data"]["whitespace_pct"].as_f64().unwrap_or(0.0) >= 15.0,
        "Expected deliberate breathable whitespace around clusters: {}",
        se["data"]
    );

    let au = send(
        &mut w,
        &mut lines,
        json!({"id": 16, "op": "inspect_region", "args": {"mode": "audit_craft"}}),
    )
    .await;
    assert!(
        au["data"]["silhouette_ascii"]["front_skyline"]
            .as_array()
            .unwrap()
            .len()
            >= 4
    );
    assert!(au["data"]["metrics"]["liveliness_score"].as_i64().unwrap() >= 30);

    drop(w);
    let _ = srv.await;
}

#[tokio::test]
async fn test_tcp_weak_auth_token_enforcement() {
    let tmp =
        std::env::temp_dir().join(format!("ouranix_tcp_auth_{}", crate::projects::now_unix()));
    let base = make_test_state();
    let st = Arc::new(AppState {
        workflows: crate::projects::WorkflowManager::init(
            base.assets_dir.clone(),
            tmp.join("projects"),
            base.mods.clone(),
        ),
        mods: base.mods.clone(),
        library: base.library.clone(),
        prompt_perturb: base.prompt_perturb.clone(),
        user_config: base.user_config.clone(),
        config_path: tmp.join("config.json"),
        sse_sessions: base.sse_sessions.clone(),
        studio_jobs: base.studio_jobs.clone(),
        assets_dir: base.assets_dir.clone(),
        exports_dir: tmp.join("exports"),
        web_dir: base.web_dir.clone(),
        port: 7860,
        tcp_port: 7861,
        allow_remote: true,
        trusted_proxy: false,
        auth_token: Some("tcp-s3cr3t".to_string()),
        audit_log: Arc::new(crate::audit_log::AuditLogger::new(tmp.join("audit.jsonl"))),
        http_inflight_sem: Arc::new(tokio::sync::Semaphore::new(
            crate::server::DEFAULT_HTTP_MAX_CONCURRENT,
        )),
        http_rate_limiter: Arc::new(parking_lot::Mutex::new(
            crate::server::HttpRateLimiter::for_mode(true),
        )),
        tcp_part_ledger: Arc::new(TcpPartLedger::new()),
        capture_dedup: Arc::new(crate::mcp::CaptureDedupCache::new()),
        weak_ledger: Arc::new(crate::weak_mode::WeakLedger::new()),
        mutation_ledger: Arc::new(crate::mcp::MutationLedger::new()),
        auth_exchange: Arc::new(parking_lot::Mutex::new(
            crate::server::AuthExchangeStore::new(),
        )),
    });
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let st_srv = st.clone();
    let srv = tokio::spawn(async move {
        if let Ok((stream, _)) = listener.accept().await {
            handle_tcp_connection(st_srv, stream).await;
        }
    });

    let client = TcpStream::connect(addr).await.unwrap();
    let (r, mut w) = client.into_split();
    let mut lines = BufReader::new(r).lines();

    async fn send(
        w: &mut tokio::net::tcp::OwnedWriteHalf,
        lines: &mut tokio::io::Lines<BufReader<tokio::net::tcp::OwnedReadHalf>>,
        v: Value,
    ) -> Value {
        let mut s = serde_json::to_string(&v).unwrap();
        s.push('\n');
        w.write_all(s.as_bytes()).await.unwrap();
        w.flush().await.unwrap();
        let line = lines.next_line().await.unwrap().unwrap();
        serde_json::from_str(&line).unwrap()
    }

    // 1. Unauthenticated frame -> UNAUTHORIZED
    let r1 = send(&mut w, &mut lines, json!({"id": 1, "op": "status"})).await;
    assert_eq!(r1["ok"], false);
    assert_eq!(r1["top_defects"][0]["code"], "UNAUTHORIZED");

    // 2. Wrong token -> UNAUTHORIZED
    let r2 = send(
        &mut w,
        &mut lines,
        json!({"id": 2, "op": "auth", "token": "wrong"}),
    )
    .await;
    assert_eq!(r2["ok"], false);
    assert_eq!(r2["top_defects"][0]["code"], "UNAUTHORIZED");

    // 3. Correct token -> pass, then subsequent ops succeed cleanly
    let r3 = send(
        &mut w,
        &mut lines,
        json!({"id": 3, "op": "auth", "token": "tcp-s3cr3t"}),
    )
    .await;
    assert_eq!(r3["ok"], true);
    let r4 = send(&mut w, &mut lines, json!({"id": 4, "op": "ping"})).await;
    assert_eq!(r4["ok"], true);

    drop(w);
    let _ = srv.await;

    // Verify structured TCP audit log recorded unauthorized + auth + ping AND redacted the secret token!
    let audit_raw =
        std::fs::read_to_string(tmp.join("audit.jsonl")).expect("TCP audit.jsonl must exist");
    assert!(
        !audit_raw.contains("tcp-s3cr3t"),
        "TCP secret token must be redacted in audit.jsonl"
    );
    let entries: Vec<Value> = audit_raw
        .lines()
        .map(|l| serde_json::from_str::<Value>(l).expect("Valid JSONL audit entry"))
        .collect();
    assert!(
        entries
            .iter()
            .any(|e| e["channel"] == "tcp" && e["status"] == "unauthorized")
    );
    assert!(entries.iter().any(|e| e["channel"] == "tcp"
        && e["op"] == "auth"
        && e["status"] == "ok"
        && e["args_summary"]["token"] == "[REDACTED]"));
    assert!(
        entries
            .iter()
            .any(|e| e["channel"] == "tcp" && e["op"] == "ping" && e["status"] == "ok")
    );

    let _ = std::fs::remove_dir_all(&tmp);
}

#[tokio::test]
async fn test_tcp_weak_bounded_line_timeout_and_connection_semaphore() {
    let st = make_test_state();

    // 1. Oversized frame WITHOUT newline must fail immediately via `take()` cap without buffering unbounded bytes
    {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let st_srv = st.clone();
        let srv = tokio::spawn(async move {
            if let Ok((stream, _)) = listener.accept().await {
                handle_tcp_connection_with_limits(
                    st_srv,
                    stream,
                    "test-peer".to_string(),
                    256,
                    std::time::Duration::from_secs(5),
                )
                .await;
            }
        });
        let client = TcpStream::connect(addr).await.unwrap();
        let (r, mut w) = client.into_split();
        let mut lines = BufReader::new(r).lines();
        // Send 1024 bytes with NO newline!
        let _ = w.write_all(&vec![b'A'; 1024]).await;
        let _ = w.flush().await;
        let resp_line = lines
            .next_line()
            .await
            .unwrap()
            .expect("must receive FRAME_TOO_LARGE");
        let v: Value = serde_json::from_str(&resp_line).unwrap();
        assert_eq!(v["top_defects"][0]["code"], "FRAME_TOO_LARGE");
        drop(w);
        let _ = srv.await;
    }

    // 2. Idle timeout must disconnect stalled clients cleanly
    {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let st_srv = st.clone();
        let srv = tokio::spawn(async move {
            if let Ok((stream, _)) = listener.accept().await {
                handle_tcp_connection_with_limits(
                    st_srv,
                    stream,
                    "test-peer".to_string(),
                    4096,
                    std::time::Duration::from_millis(80),
                )
                .await;
            }
        });
        let client = TcpStream::connect(addr).await.unwrap();
        let (r, _w) = client.into_split();
        let mut lines = BufReader::new(r).lines();
        let resp_line = lines
            .next_line()
            .await
            .unwrap()
            .expect("must receive IDLE_TIMEOUT");
        let v: Value = serde_json::from_str(&resp_line).unwrap();
        assert_eq!(v["top_defects"][0]["code"], "IDLE_TIMEOUT");
        let _ = srv.await;
    }

    // 3. Connection Semaphore must cap concurrent sessions and emit TOO_MANY_CONNECTIONS
    {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let st_srv = st.clone();
        let srv = tokio::spawn(async move {
            let _ = serve_tcp_weak_listener(st_srv, listener, 1, std::time::Duration::from_secs(5))
                .await;
        });

        // Hold slot #1 open with an active ping
        let c1 = TcpStream::connect(addr).await.unwrap();
        let (r1, mut w1) = c1.into_split();
        let mut l1 = BufReader::new(r1).lines();
        w1.write_all(b"{\"id\":1,\"op\":\"ping\"}\n").await.unwrap();
        w1.flush().await.unwrap();
        let p1: Value = serde_json::from_str(&l1.next_line().await.unwrap().unwrap()).unwrap();
        assert_eq!(p1["ok"], true);

        // Second concurrent connection must be rejected with TOO_MANY_CONNECTIONS
        let c2 = TcpStream::connect(addr).await.unwrap();
        let (r2, _w2) = c2.into_split();
        let mut l2 = BufReader::new(r2).lines();
        let busy_line = l2
            .next_line()
            .await
            .unwrap()
            .expect("must receive TOO_MANY_CONNECTIONS");
        let v2: Value = serde_json::from_str(&busy_line).unwrap();
        assert_eq!(v2["top_defects"][0]["code"], "TOO_MANY_CONNECTIONS");

        drop(w1);
        drop(l1);
        srv.abort();
    }
}

#[test]
fn test_tcp_truncation_preserves_blocking_defects_and_export_allowed() {
    // Construct a >10 KB audit_craft payload that forces the `essential` truncation fallback!
    let big_pad = "X".repeat(9600);
    let huge_audit = json!({
        "mode": "audit_craft",
        "verdict": "FAIL",
        "export_allowed": false,
        "audit_scope": "arch_edit_bounds",
        "defect_budget": {
            "blocking_count": 2,
            "advisory_count": 0,
            "summary": "结构：2 项阻断 / 0 项建议",
            "summary_ascii": "STRUCT: 2 BLOCK / 0 ADV",
            "items": []
        },
        "blocking_defects": [
            {
                "code": "UNREACHABLE_SEALED_INTERIOR",
                "severity": "fail",
                "blocking": true,
                "message": "Interior cavity cannot be reached from exterior",
                "auto_fixable": true,
                "fix_tool": "ouranix_fix",
                "huge_extra": "A".repeat(1200)
            },
            {
                "code": "FLOATING_BLOCKS",
                "severity": "fixable",
                "blocking": true,
                "message": "Found 2 floating clusters",
                "auto_fixable": true,
                "fix_tool": "ouranix_fix"
            }
        ],
        "defects": [
            {
                "code": "UNREACHABLE_SEALED_INTERIOR",
                "severity": "fail",
                "blocking": true,
                "message": "Interior cavity cannot be reached from exterior"
            }
        ],
        "extra_huge_blob": big_pad
    });

    let env = pack_receipt_v2(
        json!(99),
        "audit_craft",
        true,
        "fail",
        "audit failed".to_string(),
        ReceiptExtras {
            data: Some(huge_audit),
            ..Default::default()
        },
    );
    let d = &env["data"];
    assert_eq!(d["truncated"], json!(true));
    assert!(d["original_chars"].as_u64().unwrap_or(0) > 8192);
    assert_eq!(d["export_allowed"], json!(false));
    assert_eq!(d["audit_scope"], json!("arch_edit_bounds"));
    let bdefs = d["blocking_defects"]
        .as_array()
        .expect("blocking_defects must survive truncation");
    assert_eq!(bdefs.len(), 2);
    assert_eq!(bdefs[0]["code"], json!("UNREACHABLE_SEALED_INTERIOR"));
    assert_eq!(bdefs[0]["auto_fixable"], json!(true));
    assert!(
        bdefs[0].get("huge_extra").is_none(),
        "Oversized subfields should be trimmed"
    );

    // Also verify `ignored_args`, `aliased_args`, and `warnings` surface at top level AND survive truncation!
    let ignored_payload = json!({
        "ok": true,
        "kind": "east_asian_roof",
        "ignored_args": ["bogus_flag", "overhang"],
        "aliased_args": { "w": "rx=8 (half of w=16)" },
        "warnings": ["Ignored unrecognized argument(s) for build_structure kind 'east_asian_roof': 'bogus_flag', 'overhang'."],
        "huge_blob": big_pad
    });
    let env_ig = pack_receipt_v2(
        json!(100),
        "build_structure",
        true,
        "pass",
        "build ok".to_string(),
        ReceiptExtras {
            data: Some(ignored_payload),
            ..Default::default()
        },
    );
    assert_eq!(env_ig["ignored_args"], json!(["bogus_flag", "overhang"]));
    assert_eq!(
        env_ig["data"]["ignored_args"],
        json!(["bogus_flag", "overhang"])
    );
    assert!(env_ig["warnings"].as_array().is_some_and(|a| !a.is_empty()));
    assert!(env_ig["aliased_args"]["w"].is_string());
}

#[tokio::test]
async fn test_tcp_load_world_syncs_session_rehydrates_parts_and_atomic_audit_see() {
    let (st, tmp) = crate::server::make_test_app_state("tcp_load_sync_atomic");
    let mut sess: Option<String> = None;
    let mut last_hash: Option<String> = None;

    // 1. Create & save world `t1` with 1 named architectural part
    let r_new1 = handle_tcp_request(
        st.clone(),
        json!({ "id": 1, "op": "new_world", "args": { "name": "t1" } }),
        &mut sess,
        &mut last_hash,
    )
    .await;
    assert_eq!(r_new1["ok"], json!(true), "new_world t1: {}", r_new1);
    assert_eq!(sess.as_deref(), Some("t1"));
    let _ = handle_tcp_request(
        st.clone(),
        json!({ "id": 2, "op": "sculpt_terrain", "part_id": "site_t1", "args": { "cx": 0, "cz": 0, "rx": 18, "rz": 18, "profile": "flat", "base_y": 63 } }),
        &mut sess,
        &mut last_hash,
    )
    .await;
    let _ = handle_tcp_request(
        st.clone(),
        json!({ "id": 3, "op": "build_structure", "part_id": "hall_t1", "args": { "kind": "hall_box", "cx": 0, "y": 64, "cz": 0, "w": 11, "h": 9, "d": 11, "wall": "stone_bricks", "trim": "deepslate_bricks", "detail_level": "high" } }),
        &mut sess,
        &mut last_hash,
    )
    .await;
    let r_save1 = handle_tcp_request(
        st.clone(),
        json!({ "id": 4, "op": "save_world" }),
        &mut sess,
        &mut last_hash,
    )
    .await;
    assert_eq!(r_save1["ok"], json!(true), "save_world t1: {}", r_save1);

    // 2. Create & save world `t2` with 2 named architectural parts + distinct block count
    let r_new2 = handle_tcp_request(
        st.clone(),
        json!({ "id": 5, "op": "new_world", "args": { "name": "t2" } }),
        &mut sess,
        &mut last_hash,
    )
    .await;
    assert_eq!(r_new2["ok"], json!(true), "new_world t2: {}", r_new2);
    assert_eq!(sess.as_deref(), Some("t2"));
    let _ = handle_tcp_request(
        st.clone(),
        json!({ "id": 6, "op": "sculpt_terrain", "part_id": "site_t2", "args": { "cx": 0, "cz": 0, "rx": 20, "rz": 20, "profile": "flat", "base_y": 63 } }),
        &mut sess,
        &mut last_hash,
    )
    .await;
    let _ = handle_tcp_request(
        st.clone(),
        json!({ "id": 7, "op": "build_structure", "part_id": "hall_t2", "args": { "kind": "hall_box", "cx": 0, "y": 64, "cz": 0, "w": 13, "h": 9, "d": 11, "wall": "bricks", "trim": "polished_deepslate", "detail_level": "high" } }),
        &mut sess,
        &mut last_hash,
    )
    .await;
    let _ = handle_tcp_request(
        st.clone(),
        json!({ "id": 8, "op": "build_structure", "part_id": "roof_t2", "args": { "kind": "roof_gable", "cx": 0, "y": 73, "cz": 0, "w": 13, "d": 11, "roof": "deepslate_tiles", "wall": "bricks" } }),
        &mut sess,
        &mut last_hash,
    )
    .await;
    let r_save2 = handle_tcp_request(
        st.clone(),
        json!({ "id": 9, "op": "save_world" }),
        &mut sess,
        &mut last_hash,
    )
    .await;
    assert_eq!(r_save2["ok"], json!(true), "save_world t2: {}", r_save2);

    // 3. Pin session back to `t1`, clear TCP ledger to simulate fresh server/reconnect,
    //    then call `load_world` with `args: { world_id: "t2" }` (exact race reproduction!).
    sess = Some("t1".to_string());
    st.tcp_part_ledger.clear_world("t2");
    let r_load2 = handle_tcp_request(
        st.clone(),
        json!({ "id": 10, "op": "load_world", "args": { "world_id": "t2" } }),
        &mut sess,
        &mut last_hash,
    )
    .await;
    assert_eq!(r_load2["ok"], json!(true), "load_world t2: {}", r_load2);
    assert_eq!(
        sess.as_deref(),
        Some("t2"),
        "load_world must immediately update session_world to t2"
    );

    // 4. VERY NEXT `status` & `parts` & `audit_see` with ZERO explicit world arg must see `t2` + rehydrated parts!
    let r_st = handle_tcp_request(
        st.clone(),
        json!({ "id": 11, "op": "status" }),
        &mut sess,
        &mut last_hash,
    )
    .await;
    assert_eq!(
        r_st["data"]["world_id"],
        json!("t2"),
        "status stuck on old world: {}",
        r_st
    );
    assert_eq!(r_st["data"]["active_world_id"], json!("t2"));
    assert!(
        r_st["data"]["parts_count"].as_u64().unwrap_or(0) >= 3,
        "load_world must rehydrate saved parts into tcp_part_ledger: {}",
        r_st
    );

    let r_parts = handle_tcp_request(
        st.clone(),
        json!({ "id": 12, "op": "parts" }),
        &mut sess,
        &mut last_hash,
    )
    .await;
    let part_ids: Vec<&str> = r_parts["data"]["parts"]
        .as_array()
        .expect("parts array")
        .iter()
        .filter_map(|p| p["id"].as_str())
        .collect();
    assert!(
        part_ids.contains(&"hall_t2"),
        "missing hall_t2: {:?}",
        part_ids
    );
    assert!(
        part_ids.contains(&"roof_t2"),
        "missing roof_t2: {:?}",
        part_ids
    );

    // 5. Atomic `audit_see` binds audit + preview to ONE consistent snapshot of `t2`!
    let r_as = handle_tcp_request(
        st.clone(),
        json!({ "id": 13, "op": "audit_see", "args": { "mode": "parts_color", "width": 320, "height": 180 } }),
        &mut sess,
        &mut last_hash,
    )
    .await;
    assert_eq!(
        r_as["data"]["world_id"],
        json!("t2"),
        "audit_see wrong world: {}",
        r_as
    );
    assert_eq!(r_as["data"]["snapshot_consistent"], json!(true));
    assert_eq!(r_as["preview"]["world_id"], json!("t2"));
    assert_eq!(
        r_as["preview"]["world_rev"], r_as["data"]["world_rev"],
        "audit and preview must share exact world_rev"
    );
    assert_eq!(
        r_as["preview"]["parts_count"], r_as["data"]["parts_count"],
        "audit and preview must share exact parts_count"
    );
    assert!(
        r_as["preview"]["legend"]
            .as_array()
            .map(|a| a.len() >= 3)
            .unwrap_or(false),
        "parts_color legend must render rehydrated parts: {}",
        r_as["preview"]
    );

    // 6. Alias `load_world(args: { id: "t1" })` switches immediately back to `t1`
    let r_load1 = handle_tcp_request(
        st.clone(),
        json!({ "id": 14, "op": "load_world", "args": { "id": "t1" } }),
        &mut sess,
        &mut last_hash,
    )
    .await;
    assert_eq!(
        r_load1["ok"],
        json!(true),
        "load_world t1 via id alias: {}",
        r_load1
    );
    assert_eq!(sess.as_deref(), Some("t1"));
    let r_st1 = handle_tcp_request(
        st.clone(),
        json!({ "id": 15, "op": "status" }),
        &mut sess,
        &mut last_hash,
    )
    .await;
    assert_eq!(r_st1["data"]["world_id"], json!("t1"));
    assert_eq!(r_st1["data"]["parts_count"], json!(2));

    let _ = std::fs::remove_dir_all(&tmp);
}

#[tokio::test]
async fn tcp_explicit_world_id_respected_and_pipe_rolls_back_atomically() {
    let (st, tmp) = crate::server::make_test_app_state("tcp_atomic_world_id");
    let mut sess: Option<String> = Some("w_session".to_string());
    let mut last_hash: Option<String> = None;

    // 1. Explicit `args.world_id` on `palette_harmony` and `sculpt_stream` MUST target `w_explicit`, NOT `w_session`!
    let ph = handle_tcp_request(
        st.clone(),
        json!({
            "id": 1,
            "op": "palette_harmony",
            "args": { "world_id": "w_explicit", "anchor": "#8C5A3C", "harmony": "analogous" }
        }),
        &mut sess,
        &mut last_hash,
    )
    .await;
    assert_eq!(ph["ok"], json!(true), "palette_harmony failed: {}", ph);
    assert_eq!(
        sess.as_deref(),
        Some("w_session"),
        "args.world_id must not clobber session_world"
    );

    let st_res = handle_tcp_request(
        st.clone(),
        json!({
            "id": 2,
            "op": "sculpt_stream",
            "part_id": "brook_exp",
            "args": {
                "world_id": "w_explicit",
                "points": [[-6, 0], [6, 0]],
                "water_y": 64,
                "width": 2.0
            }
        }),
        &mut sess,
        &mut last_hash,
    )
    .await;
    assert_eq!(
        st_res["ok"],
        json!(true),
        "sculpt_stream failed: {}",
        st_res
    );
    let exp_blocks: usize = st
        .workflows
        .get_or_create(Some("w_explicit"), None)
        .world
        .read()
        .chunks
        .values()
        .map(|c| c.non_air)
        .sum();
    let sess_blocks: usize = st
        .workflows
        .get_or_create(Some("w_session"), None)
        .world
        .read()
        .chunks
        .values()
        .map(|c| c.non_air)
        .sum();
    assert!(
        exp_blocks > 0,
        "sculpt_stream must write to explicit world_id 'w_explicit'"
    );
    assert_eq!(
        sess_blocks, 0,
        "sculpt_stream must NOT leak writes into session_world 'w_session'"
    );

    // 2. Atomic `pipe` rolls back ALL earlier steps (voxels, world.parts, tcp_part_ledger) when step 2 fails!
    let r_pipe_fail = handle_tcp_request(
        st.clone(),
        json!({
            "id": 3,
            "op": "pipe",
            "args": {
                "world_id": "w_atomic",
                "steps": [
                    {
                        "op": "fill_box",
                        "part_id": "p_base",
                        "args": { "x0": -2, "y0": 64, "z0": -2, "x1": 2, "y1": 64, "z1": 2, "block": "stone_bricks" }
                    },
                    {
                        "op": "fill_box",
                        "part_id": "p_pillar",
                        "args": { "x0": 0, "y0": 65, "z0": 0, "x1": 0, "y1": 68, "z1": 0, "block": "oak_planks" }
                    },
                    {
                        "op": "sculpt_stream",
                        "part_id": "p_bad",
                        "args": { "points": [] }
                    }
                ]
            }
        }),
        &mut sess,
        &mut last_hash,
    )
    .await;
    assert_eq!(r_pipe_fail["ok"], json!(false), "pipe must fail on step 2");
    assert_eq!(
        r_pipe_fail["data"]["rolled_back"],
        json!(true),
        "pipe must report rolled_back=true: {}",
        r_pipe_fail
    );
    assert!(
        r_pipe_fail["data"]["reverted_steps"].as_u64().unwrap_or(0) >= 2,
        "pipe must revert both earlier steps: {}",
        r_pipe_fail
    );
    let wf_atomic = st.workflows.get_or_create(Some("w_atomic"), None);
    let (atomic_blocks, atomic_uid, atomic_parts_len, atomic_redo_len) = {
        let w = wf_atomic.world.read();
        let nb: usize = w.chunks.values().map(|c| c.non_air).sum();
        (nb, w.uid, w.parts.len(), w.redo_stack.len())
    };
    assert_eq!(
        atomic_blocks, 0,
        "atomic pipe rollback must restore 0 blocks"
    );
    assert_eq!(
        atomic_parts_len, 0,
        "atomic pipe rollback must restore world.parts"
    );
    assert_eq!(
        atomic_redo_len, 0,
        "atomic pipe rollback must not leave aborted steps in redo_stack"
    );
    assert!(
        st.tcp_part_ledger
            .list_parts(&wf_atomic.id, atomic_uid)
            .is_empty(),
        "atomic pipe rollback must restore tcp_part_ledger"
    );

    // 3. Atomic `pipe` MUST still roll back cleanly even when `steps.len() > max_undo_depth`!
    let wf_tiny = st.workflows.get_or_create(Some("w_tiny_cap"), None);
    wf_tiny.world.write().set_max_undo_depth(2);
    let r_pipe_overflow = handle_tcp_request(
        st.clone(),
        json!({
            "id": 4,
            "op": "pipe",
            "args": {
                "world_id": "w_tiny_cap",
                "steps": [
                    { "op": "fill_box", "part_id": "s1", "args": { "x0": 0, "y0": 64, "z0": 0, "x1": 1, "y1": 64, "z1": 1, "block": "stone_bricks" } },
                    { "op": "fill_box", "part_id": "s2", "args": { "x0": 2, "y0": 64, "z0": 0, "x1": 3, "y1": 64, "z1": 1, "block": "stone_bricks" } },
                    { "op": "fill_box", "part_id": "s3", "args": { "x0": 4, "y0": 64, "z0": 0, "x1": 5, "y1": 64, "z1": 1, "block": "stone_bricks" } },
                    { "op": "fill_box", "part_id": "s4", "args": { "x0": 6, "y0": 64, "z0": 0, "x1": 7, "y1": 64, "z1": 1, "block": "stone_bricks" } },
                    { "op": "sculpt_stream", "part_id": "s5_fail", "args": { "points": [] } }
                ]
            }
        }),
        &mut sess,
        &mut last_hash,
    )
    .await;
    assert_eq!(r_pipe_overflow["ok"], json!(false));
    assert_eq!(r_pipe_overflow["data"]["rolled_back"], json!(true));
    assert!(
        r_pipe_overflow["data"]["reverted_steps"]
            .as_u64()
            .unwrap_or(0)
            >= 4,
        "all 4 steps must revert despite max_undo_depth=2: {}",
        r_pipe_overflow
    );
    {
        let w = wf_tiny.world.read();
        let nb: usize = w.chunks.values().map(|c| c.non_air).sum();
        assert_eq!(
            nb, 0,
            "all blocks must roll back even past max_undo_depth=2"
        );
        assert_eq!(
            w.max_undo_depth, 2,
            "original max_undo_depth must be restored"
        );
        assert!(w.parts.is_empty());
    }

    let _ = std::fs::remove_dir_all(&tmp);
}

#[tokio::test]
async fn tcp_unknown_op_suggests_closest_and_returns_structured_defect() {
    let (st, tmp) = crate::server::make_test_app_state("tcp_unknown_op");
    let mut sess = None;
    let mut last_hash = None;
    let r = handle_tcp_request(
        st,
        json!({ "id": 1, "op": "fil_box", "args": {} }),
        &mut sess,
        &mut last_hash,
    )
    .await;
    assert_eq!(r["ok"], json!(false));
    assert_eq!(r["top_defects"][0]["code"], json!("UNKNOWN_OP"));
    assert!(
        r["top_defects"][0]["did_you_mean"].is_string(),
        "typo 'fil_box' should suggest closest op: {}",
        r
    );
    let _ = std::fs::remove_dir_all(&tmp);
}

#[tokio::test]
async fn tcp_auth_handshake_blocks_unauthenticated_and_unlocks_on_valid_token() {
    let (st_raw, tmp) = crate::server::make_test_app_state("tcp_auth_gate");
    let mut st_owned = Arc::try_unwrap(st_raw).ok().unwrap();
    st_owned.auth_token = Some("tcp-s3cr3t-999".to_string());
    let st = Arc::new(st_owned);

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let srv_st = st.clone();
    let srv = tokio::spawn(async move {
        if let Ok((stream, _)) = listener.accept().await {
            handle_tcp_connection(srv_st, stream).await;
        }
    });

    let stream = TcpStream::connect(addr).await.unwrap();
    let (r, mut w) = stream.into_split();
    let mut lines = BufReader::new(r).lines();

    // 1. Unauthenticated `status` must be rejected
    w.write_all(b"{\"id\":1,\"op\":\"status\"}\n")
        .await
        .unwrap();
    let r1: Value = serde_json::from_str(&lines.next_line().await.unwrap().unwrap()).unwrap();
    assert_eq!(r1["ok"], json!(false));
    assert_eq!(r1["top_defects"][0]["code"], json!("UNAUTHORIZED"));

    // 2. Wrong auth token must fail
    w.write_all(b"{\"id\":2,\"op\":\"auth\",\"token\":\"wrong\"}\n")
        .await
        .unwrap();
    let r2: Value = serde_json::from_str(&lines.next_line().await.unwrap().unwrap()).unwrap();
    assert_eq!(r2["ok"], json!(false));

    // 3. Correct auth token unlocks session
    w.write_all(b"{\"id\":3,\"op\":\"auth\",\"token\":\"tcp-s3cr3t-999\"}\n")
        .await
        .unwrap();
    let r3: Value = serde_json::from_str(&lines.next_line().await.unwrap().unwrap()).unwrap();
    assert_eq!(r3["ok"], json!(true));

    // 4. Subsequent `status` succeeds
    w.write_all(b"{\"id\":4,\"op\":\"status\"}\n")
        .await
        .unwrap();
    let r4: Value = serde_json::from_str(&lines.next_line().await.unwrap().unwrap()).unwrap();
    assert_eq!(r4["ok"], json!(true));

    drop(w);
    drop(lines);
    srv.abort();
    let _ = std::fs::remove_dir_all(&tmp);
}

#[tokio::test]
async fn tcp_malformed_json_line_returns_error_without_dropping_connection() {
    let (st, tmp) = crate::server::make_test_app_state("tcp_malformed_json");
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let srv_st = st.clone();
    let srv = tokio::spawn(async move {
        if let Ok((stream, _)) = listener.accept().await {
            handle_tcp_connection(srv_st, stream).await;
        }
    });

    let stream = TcpStream::connect(addr).await.unwrap();
    let (r, mut w) = stream.into_split();
    let mut lines = BufReader::new(r).lines();

    w.write_all(b"{not valid json\n").await.unwrap();
    let bad: Value = serde_json::from_str(&lines.next_line().await.unwrap().unwrap()).unwrap();
    assert_eq!(bad["ok"], json!(false));

    // Connection stays alive for the next valid ping
    w.write_all(b"{\"id\":2,\"op\":\"ping\"}\n").await.unwrap();
    let ok: Value = serde_json::from_str(&lines.next_line().await.unwrap().unwrap()).unwrap();
    assert_eq!(ok["ok"], json!(true));

    drop(w);
    drop(lines);
    srv.abort();
    let _ = std::fs::remove_dir_all(&tmp);
}

#[tokio::test]
async fn tcp_dispatch_geometry_set_replace_and_inspect_commands() {
    let (st, tmp) = crate::server::make_test_app_state("tcp_geom_dispatch");
    let mut sess = Some("geom_w".to_string());
    let mut last_hash = None;

    let r_fill = handle_tcp_request(
        st.clone(),
        json!({ "id": 1, "op": "fill_box", "part_id": "pad", "args": { "x0": 0, "y0": 64, "z0": 0, "x1": 3, "y1": 64, "z1": 3, "block": "stone_bricks" } }),
        &mut sess,
        &mut last_hash,
    )
    .await;
    assert_eq!(r_fill["ok"], json!(true));

    let r_set = handle_tcp_request(
        st.clone(),
        json!({ "id": 2, "op": "set_blocks", "part_id": "trim", "args": { "blocks": [{"x": 0, "y": 65, "z": 0, "block": "oak_planks"}] } }),
        &mut sess,
        &mut last_hash,
    )
    .await;
    assert_eq!(r_set["ok"], json!(true));

    let r_rep = handle_tcp_request(
        st.clone(),
        json!({ "id": 3, "op": "replace_blocks", "args": { "x0": 0, "y0": 64, "z0": 0, "x1": 3, "y1": 64, "z1": 3, "from": "stone_bricks", "to": "deepslate_bricks" } }),
        &mut sess,
        &mut last_hash,
    )
    .await;
    assert_eq!(r_rep["ok"], json!(true));

    let r_insp = handle_tcp_request(
        st.clone(),
        json!({ "id": 4, "op": "inspect_region", "args": { "x0": 0, "y0": 64, "z0": 0, "x1": 3, "y1": 65, "z1": 3, "mode": "stats" } }),
        &mut sess,
        &mut last_hash,
    )
    .await;
    assert_eq!(r_insp["ok"], json!(true));
    let _ = std::fs::remove_dir_all(&tmp);
}

#[tokio::test]
async fn tcp_dispatch_roof_vault_and_curve_commands() {
    let (st, tmp) = crate::server::make_test_app_state("tcp_arch_dispatch");
    let mut sess = Some("arch_w".to_string());
    let mut last_hash = None;

    let r_hall = handle_tcp_request(
        st.clone(),
        json!({ "id": 1, "op": "build_structure", "part_id": "hall", "args": { "kind": "hall_box", "cx": 0, "y": 64, "cz": 0, "w": 9, "h": 5, "d": 7 } }),
        &mut sess,
        &mut last_hash,
    )
    .await;
    assert_eq!(r_hall["ok"], json!(true));

    let r_roof = handle_tcp_request(
        st.clone(),
        json!({ "id": 2, "op": "build_structure", "part_id": "roof", "args": { "kind": "parametric_roof", "cx": 0, "y": "@hall.top_y", "cz": 0, "w": 11, "d": 9, "h": 4, "roof_block": "deepslate_tile_stairs", "gable_block": "spruce_planks" } }),
        &mut sess,
        &mut last_hash,
    )
    .await;
    assert_eq!(
        r_roof["ok"],
        json!(true),
        "parametric_roof failed: {}",
        r_roof
    );

    let r_curve = handle_tcp_request(
        st.clone(),
        json!({ "id": 3, "op": "sculpt_curve", "part_id": "arch_rib", "args": { "points": [[-4, 64, 8], [0, 68, 8], [4, 64, 8]], "radius": 0.6, "block": "stone_bricks" } }),
        &mut sess,
        &mut last_hash,
    )
    .await;
    assert_eq!(
        r_curve["ok"],
        json!(true),
        "sculpt_curve failed: {}",
        r_curve
    );
    let _ = std::fs::remove_dir_all(&tmp);
}

#[tokio::test]
async fn tcp_region_lock_blocks_foreign_agent_writes() {
    let (st, tmp) = crate::server::make_test_app_state("tcp_region_lock");
    let mut sess = Some("lock_w".to_string());
    let mut last_hash = None;

    let claim = handle_tcp_request(
        st.clone(),
        json!({ "id": 1, "op": "claim_region", "args": { "agent_id": "agent_a", "x0": -10, "z0": -10, "x1": 10, "z1": 10, "note": "west wing" } }),
        &mut sess,
        &mut last_hash,
    )
    .await;
    assert_eq!(claim["ok"], json!(true), "claim_region failed: {}", claim);

    // Foreign agent_b attempting to write inside [-10..10] MUST be refused
    let blocked = handle_tcp_request(
        st.clone(),
        json!({ "id": 2, "op": "fill_box", "part_id": "intruder", "args": { "agent_id": "agent_b", "x0": 0, "y0": 64, "z0": 0, "x1": 2, "y1": 65, "z1": 2, "block": "stone" } }),
        &mut sess,
        &mut last_hash,
    )
    .await;
    assert_eq!(
        blocked["ok"],
        json!(false),
        "foreign agent must be blocked by region lock: {}",
        blocked
    );

    // Owning agent_a succeeds cleanly
    let allowed = handle_tcp_request(
        st.clone(),
        json!({ "id": 3, "op": "fill_box", "part_id": "owner_pad", "args": { "agent_id": "agent_a", "x0": 0, "y0": 64, "z0": 0, "x1": 2, "y1": 64, "z1": 2, "block": "stone_bricks" } }),
        &mut sess,
        &mut last_hash,
    )
    .await;
    assert_eq!(
        allowed["ok"],
        json!(true),
        "owner must succeed: {}",
        allowed
    );
    let _ = std::fs::remove_dir_all(&tmp);
}

#[tokio::test]
async fn tcp_craft_gate_blocks_all_four_export_formats_on_defects() {
    let (st, tmp) = crate::server::make_test_app_state("tcp_gate_all_exports");
    let mut sess = Some("defective_w".to_string());
    let mut last_hash = None;

    // Build a ground pad plus a glaring floating cluster (blocking FLOATING_BLOCKS defect)
    let _ = handle_tcp_request(
        st.clone(),
        json!({ "id": 1, "op": "fill_box", "part_id": "ground", "args": { "x0": -4, "y0": 63, "z0": -4, "x1": 4, "y1": 63, "z1": 4, "block": "grass_block" } }),
        &mut sess,
        &mut last_hash,
    )
    .await;
    let _ = handle_tcp_request(
        st.clone(),
        json!({ "id": 2, "op": "fill_box", "part_id": "floater", "args": { "x0": 0, "y0": 80, "z0": 0, "x1": 2, "y1": 81, "z1": 2, "block": "stone_bricks" } }),
        &mut sess,
        &mut last_hash,
    )
    .await;

    for (idx, exp_op) in [
        "export_litematic",
        "export_schem",
        "export_schematic",
        "export_world",
    ]
    .iter()
    .enumerate()
    {
        let r = handle_tcp_request(
            st.clone(),
            json!({ "id": 10 + idx, "op": exp_op, "args": { "name": "blocked_try" } }),
            &mut sess,
            &mut last_hash,
        )
        .await;
        assert_eq!(
            r["ok"],
            json!(false),
            "{exp_op} MUST be blocked by Craft Gate on floating cluster: {}",
            r
        );
    }
    let _ = std::fs::remove_dir_all(&tmp);
}

#[tokio::test]
async fn tcp_anchor_refs_resolve_and_fail_loud_on_missing_part() {
    let (st, tmp) = crate::server::make_test_app_state("tcp_anchors");
    let mut sess = Some("anchor_w".to_string());
    let mut last_hash = None;

    let r1 = handle_tcp_request(
        st.clone(),
        json!({ "id": 1, "op": "fill_box", "part_id": "plinth", "args": { "x0": -3, "y0": 64, "z0": -3, "x1": 3, "y1": 66, "z1": 3, "block": "stone_bricks" } }),
        &mut sess,
        &mut last_hash,
    )
    .await;
    assert_eq!(r1["ok"], json!(true));

    let r2 = handle_tcp_request(
        st.clone(),
        json!({ "id": 2, "op": "fill_box", "part_id": "column", "args": { "x0": "@plinth.west_x", "y0": "@plinth.top_y", "z0": "@plinth.north_z", "x1": "@plinth.west_x", "y1": 70, "z1": "@plinth.north_z", "block": "spruce_log" } }),
        &mut sess,
        &mut last_hash,
    )
    .await;
    assert_eq!(r2["ok"], json!(true), "anchor expression failed: {}", r2);

    // Missing part anchor must fail loud
    let r_bad = handle_tcp_request(
        st.clone(),
        json!({ "id": 3, "op": "fill_box", "part_id": "bad", "args": { "x0": 0, "y0": "@nonexistent.top_y", "z0": 0, "x1": 1, "y1": 70, "z1": 1, "block": "stone" } }),
        &mut sess,
        &mut last_hash,
    )
    .await;
    assert_eq!(
        r_bad["ok"],
        json!(false),
        "unresolved @anchor must fail: {}",
        r_bad
    );
    let _ = std::fs::remove_dir_all(&tmp);
}

#[tokio::test]
async fn tcp_txn_mark_and_txn_revert_restore_voxels_and_reject_unknown_mark() {
    let (st, tmp) = crate::server::make_test_app_state("tcp_txn_mark");
    let mut sess = Some("txn_w".to_string());
    let mut last_hash = None;

    let _ = handle_tcp_request(
        st.clone(),
        json!({ "id": 1, "op": "fill_box", "part_id": "base", "args": { "x0": 0, "y0": 64, "z0": 0, "x1": 1, "y1": 64, "z1": 1, "block": "stone_bricks" } }),
        &mut sess,
        &mut last_hash,
    )
    .await;
    let mk = handle_tcp_request(
        st.clone(),
        json!({ "id": 2, "op": "txn_mark", "args": { "label": "after_base" } }),
        &mut sess,
        &mut last_hash,
    )
    .await;
    assert_eq!(mk["ok"], json!(true));

    let _ = handle_tcp_request(
        st.clone(),
        json!({ "id": 3, "op": "fill_box", "part_id": "extra", "args": { "x0": 5, "y0": 64, "z0": 5, "x1": 6, "y1": 66, "z1": 6, "block": "gold_block" } }),
        &mut sess,
        &mut last_hash,
    )
    .await;
    let rev = handle_tcp_request(
        st.clone(),
        json!({ "id": 4, "op": "txn_revert", "args": { "label": "after_base" } }),
        &mut sess,
        &mut last_hash,
    )
    .await;
    assert_eq!(rev["ok"], json!(true));
    let wf = st.workflows.get_or_create(Some("txn_w"), None);
    assert_eq!(wf.world.read().get_id(5, 64, 5), 0);
    assert_ne!(wf.world.read().get_id(0, 64, 0), 0);

    let rev_bad = handle_tcp_request(
        st.clone(),
        json!({ "id": 5, "op": "txn_revert", "args": { "label": "missing_mark" } }),
        &mut sess,
        &mut last_hash,
    )
    .await;
    assert_eq!(rev_bad["ok"], json!(false));
    assert_eq!(rev_bad["top_defects"][0]["code"], json!("UNKNOWN_MARK"));
    let _ = std::fs::remove_dir_all(&tmp);
}

#[tokio::test]
async fn tcp_catalog_refspec_and_resolve_world_shorthands_dispatch() {
    let (st, tmp) = crate::server::make_test_app_state("tcp_shorthands");
    let mut sess = Some("short_w".to_string());
    let mut last_hash = None;

    let cat = handle_tcp_request(
        st.clone(),
        json!({ "id": 1, "op": "catalog" }),
        &mut sess,
        &mut last_hash,
    )
    .await;
    assert_eq!(cat["ok"], json!(true));
    assert!(cat["data"]["tcp_super_ops"].is_array());

    let rs_set = handle_tcp_request(
        st.clone(),
        json!({ "id": 2, "op": "set_refspec", "args": { "bays": 5, "declared_pose": "front" } }),
        &mut sess,
        &mut last_hash,
    )
    .await;
    assert_eq!(rs_set["ok"], json!(true), "set_refspec failed: {}", rs_set);

    let rs_get = handle_tcp_request(
        st.clone(),
        json!({ "id": 3, "op": "get_refspec" }),
        &mut sess,
        &mut last_hash,
    )
    .await;
    assert_eq!(rs_get["ok"], json!(true), "get_refspec failed: {}", rs_get);

    let rw = handle_tcp_request(
        st.clone(),
        json!({ "id": 4, "op": "resolve_world", "args": {} }),
        &mut sess,
        &mut last_hash,
    )
    .await;
    assert_eq!(rw["ok"], json!(true), "resolve_world failed: {}", rw);
    let _ = std::fs::remove_dir_all(&tmp);
}

#[tokio::test]
async fn tcp_soften_edges_and_measure_parts_dispatch() {
    let (st, tmp) = crate::server::make_test_app_state("tcp_soften_measure");
    let mut sess = Some("sm_w".to_string());
    let mut last_hash = None;

    let _ = handle_tcp_request(
        st.clone(),
        json!({ "id": 1, "op": "fill_box", "part_id": "a", "args": { "x0": 0, "y0": 64, "z0": 0, "x1": 4, "y1": 64, "z1": 4, "block": "grass_block" } }),
        &mut sess,
        &mut last_hash,
    )
    .await;
    let _ = handle_tcp_request(
        st.clone(),
        json!({ "id": 2, "op": "fill_box", "part_id": "b", "args": { "x0": 6, "y0": 64, "z0": 0, "x1": 8, "y1": 66, "z1": 4, "block": "stone_bricks" } }),
        &mut sess,
        &mut last_hash,
    )
    .await;

    let mp = handle_tcp_request(
        st.clone(),
        json!({ "id": 3, "op": "measure_parts", "args": { "a": "a", "b": "b" } }),
        &mut sess,
        &mut last_hash,
    )
    .await;
    assert_eq!(mp["ok"], json!(true), "measure_parts failed: {}", mp);

    let se = handle_tcp_request(
        st.clone(),
        json!({ "id": 4, "op": "soften_edges", "args": { "x0": 0, "y0": 64, "z0": 0, "x1": 4, "y1": 64, "z1": 4, "block": "moss_block" } }),
        &mut sess,
        &mut last_hash,
    )
    .await;
    assert_eq!(se["ok"], json!(true), "soften_edges failed: {}", se);
    let _ = std::fs::remove_dir_all(&tmp);
}
