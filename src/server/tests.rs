use super::api_mcp_ws::extract_audit_markers;
use super::security::request_has_valid_token;
use super::*;
use axum::http::{HeaderMap, HeaderValue, header};
use serde_json::Value;

#[cfg(test)]
mod config_tests {
    use super::*;
    #[test]
    fn test_v113_user_config_atomic_persistence() {
        let tmp = std::env::temp_dir().join("ouranix_test_v113_cfg.json");
        let _ = std::fs::remove_file(&tmp);
        let mut cfg = OuranixUserConfig::default();
        assert!(cfg.prompt_perturbation.enabled);
        cfg.prompt_perturbation.enabled = false;
        cfg.prompt_perturbation.intensity = 0.72;
        cfg.default_mc_version = "1.20.1".into();
        cfg.time_of_day = "sunset".into();
        cfg.last_world_id = Some("demo_city".into());
        cfg.save_atomic(&tmp).unwrap();

        let reloaded = OuranixUserConfig::load(&tmp);
        assert!(!reloaded.prompt_perturbation.enabled);
        assert!((reloaded.prompt_perturbation.intensity - 0.72).abs() < 0.001);
        assert_eq!(reloaded.default_mc_version, "1.20.1");
        assert_eq!(reloaded.time_of_day, "sunset");
        assert_eq!(reloaded.last_world_id.as_deref(), Some("demo_city"));
        let _ = std::fs::remove_file(&tmp);
    }

    #[test]
    fn test_v113_extract_audit_markers_all_modes() {
        let fl = json!({ "clusters": [{ "bbox": [18, 82, 18, 20, 83, 20], "size": 18 }] });
        let m_fl = extract_audit_markers("audit_floating", &fl);
        assert_eq!(m_fl.len(), 1);
        assert_eq!(m_fl[0]["pos"], json!([18, 82, 18]));
        assert_eq!(m_fl[0]["size"], json!([3, 2, 3]));

        let cn = json!({ "fixes": [{ "code": "ROOF_COLOR_NOISE_ZEBRA", "severity": "error", "detail": "fix", "sample_coords": [[1, 70, 2]] }] });
        let m_cn = extract_audit_markers("audit_chinese", &cn);
        assert_eq!(m_cn.len(), 1);
        assert_eq!(m_cn[0]["pos"], json!([1, 70, 2]));

        let ta = json!({ "floating_summary": fl });
        let m_ta = extract_audit_markers("text_audit", &ta);
        assert_eq!(m_ta.len(), 1);
    }
}

#[cfg(test)]
mod brush_tests {
    use super::*;
    #[test]
    fn test_voxel_brush_atomic_undo_and_connected_replace() {
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let mut w = crate::world::World::new(&assets);
        let mk = |tool: &str, pos: [i32; 3], block: &str, radius: i32, mode: &str| {
            crate::sculpt_tools::BrushApplyReq {
                world_id: None,
                tool: tool.into(),
                pos,
                block: block.into(),
                radius,
                mode: mode.into(),
                max_blocks: 500,
                symmetry: "none".into(),
                sym_origin: None,
                palette: Vec::new(),
                noise_scale: 0.35,
                overgrowth_style: "moss_flora".into(),
                mask: None,
                smooth_iterations: 1,
                preserve_sharp_edges: true,
                gradient_mode: String::new(),
            }
        };

        // 1) Place single block
        let (c1, d1, _) = crate::sculpt_tools::apply_voxel_brush_ex(
            &mut w,
            &mk(
                "place",
                [0, 10, 0],
                "oak_stairs[facing=north,half=bottom]",
                1,
                "all",
            ),
        )
        .unwrap();
        assert_eq!(c1, 1);
        assert!(!d1.is_empty());
        let _ = crate::sculpt_tools::apply_voxel_brush_ex(
            &mut w,
            &mk(
                "place",
                [1, 10, 0],
                "oak_stairs[facing=east,half=top]",
                1,
                "all",
            ),
        )
        .unwrap();
        let _ = crate::sculpt_tools::apply_voxel_brush_ex(
            &mut w,
            &mk("place", [2, 10, 0], "stone_bricks", 1, "all"),
        )
        .unwrap();

        // 2) Connected-surface replace MUST swap BOTH oak_stairs while preserving each stair's facing/half AND leave stone_bricks untouched!
        let (cr, _, _) = crate::sculpt_tools::apply_voxel_brush_ex(
            &mut w,
            &mk(
                "replace_connected",
                [0, 10, 0],
                "deepslate_tile_stairs",
                1,
                "all",
            ),
        )
        .unwrap();
        assert_eq!(cr, 2);
        assert_eq!(
            w.palette.vis(w.get_id(0, 10, 0)).full_spec,
            "minecraft:deepslate_tile_stairs[facing=north,half=bottom]"
        );
        assert_eq!(
            w.palette.vis(w.get_id(1, 10, 0)).full_spec,
            "minecraft:deepslate_tile_stairs[facing=east,half=top]"
        );
        assert_eq!(w.palette.vis(w.get_id(2, 10, 0)).base_name, "stone_bricks");

        // 3) Sphere sculpt brush
        let (cs, _, _) = crate::sculpt_tools::apply_voxel_brush_ex(
            &mut w,
            &mk("sphere", [10, 10, 10], "calcite", 2, "air_only"),
        )
        .unwrap();
        assert!(cs >= 27);
        assert_eq!(w.palette.vis(w.get_id(10, 10, 10)).base_name, "calcite");

        // 4) Undo reverts sphere cleanly; Undo again reverts connected replace cleanly back to oak_stairs!
        assert!(w.undo().is_some());
        assert_eq!(w.get_id(10, 10, 10), 0);
        assert!(w.undo().is_some());
        assert_eq!(
            w.palette.vis(w.get_id(0, 10, 0)).full_spec,
            "minecraft:oak_stairs[facing=north,half=bottom]"
        );
        assert!(w.redo().is_some());
        assert_eq!(
            w.palette.vis(w.get_id(0, 10, 0)).full_spec,
            "minecraft:deepslate_tile_stairs[facing=north,half=bottom]"
        );
    }

    async fn send_raw_http(addr: std::net::SocketAddr, req: &str) -> String {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let mut s = tokio::net::TcpStream::connect(addr).await.unwrap();
        s.write_all(req.as_bytes()).await.unwrap();
        s.flush().await.unwrap();
        let mut buf = Vec::new();
        // On Windows, Hyper may send TCP RST after writing an early 403 response to a POST without draining body.
        let _ = s.read_to_end(&mut buf).await;
        String::from_utf8_lossy(&buf).into_owned()
    }

    fn make_security_state(
        allow_remote: bool,
        auth_token: Option<String>,
        tmp: &std::path::Path,
    ) -> Arc<AppState> {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let assets = root.join("assets");
        let mods = Arc::new(crate::lock_order::ModsRwLock::new(
            crate::mods::ModRegistry::init(assets.clone(), tmp.join("mods")),
        ));
        let lib = Arc::new(crate::lock_order::LibraryRwLock::new(
            crate::library::AssetLibrary::init(tmp.join("library"), assets.clone(), None),
        ));
        let wf = WorkflowManager::init(assets.clone(), tmp.join("projects"), mods.clone());
        Arc::new(AppState {
            workflows: wf,
            mods,
            library: lib,
            prompt_perturb: Arc::new(parking_lot::RwLock::new(
                crate::micro_details::PromptPerturbConfig::default(),
            )),
            user_config: Arc::new(parking_lot::RwLock::new(OuranixUserConfig::default())),
            config_path: tmp.join("ouranix_config.json"),
            sse_sessions: Arc::new(parking_lot::RwLock::new(HashMap::new())),
            studio_jobs: Arc::new(parking_lot::RwLock::new(HashMap::new())),
            assets_dir: assets,
            exports_dir: tmp.join("exports"),
            web_dir: root.join("web"),
            port: 7860,
            tcp_port: 0,
            allow_remote,
            trusted_proxy: false,
            auth_token,
            audit_log: Arc::new(crate::audit_log::AuditLogger::new(tmp.join("audit.jsonl"))),
            http_inflight_sem: Arc::new(tokio::sync::Semaphore::new(DEFAULT_HTTP_MAX_CONCURRENT)),
            http_rate_limiter: Arc::new(parking_lot::Mutex::new(HttpRateLimiter::for_mode(
                allow_remote,
            ))),
            tcp_part_ledger: Arc::new(crate::tcp_weak::TcpPartLedger::new()),
            capture_dedup: Arc::new(crate::mcp::CaptureDedupCache::new()),
            weak_ledger: Arc::new(crate::weak_mode::WeakLedger::new()),
            mutation_ledger: Arc::new(crate::mcp::MutationLedger::new()),
            auth_exchange: Arc::new(parking_lot::Mutex::new(AuthExchangeStore::new())),
        })
    }

    #[tokio::test]
    async fn test_security_local_only_blocks_cross_origin_and_dns_rebinding_and_no_wildcard_cors() {
        let tmp = std::env::temp_dir().join(format!("ouranix_sec_local_{}", now_unix()));
        let st = make_security_state(false, None, &tmp);
        let app = build_router(st);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let srv = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        // 1. DNS Rebinding Host header (including subdomains like *.localhost and empty Host) -> 403 Forbidden
        let r_host = send_raw_http(
            addr,
            "GET /mcp HTTP/1.1\r\nHost: evil.attacker.example:7860\r\nConnection: close\r\n\r\n",
        )
        .await;
        assert!(
            r_host.starts_with("HTTP/1.1 403"),
            "Non-local Host must be 403: {}",
            r_host
        );
        let r_sub = send_raw_http(
            addr,
            "GET /mcp HTTP/1.1\r\nHost: evil.localhost:7860\r\nConnection: close\r\n\r\n",
        )
        .await;
        assert!(
            r_sub.starts_with("HTTP/1.1 403"),
            "Subdomain *.localhost Host must be 403: {}",
            r_sub
        );
        let r_empty = send_raw_http(
            addr,
            "GET /mcp HTTP/1.1\r\nHost: \r\nConnection: close\r\n\r\n",
        )
        .await;
        assert!(
            r_empty.starts_with("HTTP/1.1 403"),
            "Empty Host header must be 403: {}",
            r_empty
        );
        assert!(!super::super::security::is_local_hostname("sub.localhost"));

        // 2. Cross-site browser Origin header -> 403 Forbidden
        let r_orig = send_raw_http(addr, &format!("POST /mcp HTTP/1.1\r\nHost: {}\r\nOrigin: https://evil.example\r\nContent-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{{}}", addr)).await;
        assert!(
            r_orig.starts_with("HTTP/1.1 403"),
            "Cross-site Origin must be 403: {}",
            r_orig
        );

        // 3. Legitimate local non-browser MCP client (no Origin) -> 200 OK, NO wildcard `*` CORS, and strict CSP/security headers!
        let r_ok = send_raw_http(
            addr,
            &format!(
                "GET /mcp HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n\r\n",
                addr
            ),
        )
        .await;
        assert!(
            r_ok.starts_with("HTTP/1.1 200"),
            "Local GET /mcp must succeed: {}",
            r_ok
        );
        let r_ok_lc = r_ok.to_lowercase();
        assert!(
            !r_ok_lc.contains("access-control-allow-origin: *"),
            "Must NEVER return wildcard CORS *: {}",
            r_ok
        );
        assert!(
            r_ok_lc.contains("content-security-policy:"),
            "Must emit CSP header: {}",
            r_ok
        );
        assert!(
            r_ok_lc.contains("script-src 'self' 'sha256-")
                && !r_ok_lc.contains("script-src 'self' 'unsafe-inline'"),
            "CSP script-src must forbid 'unsafe-inline' and pin only the static importmap hash: {}",
            r_ok
        );
        assert!(
            r_ok_lc.contains("x-content-type-options: nosniff"),
            "Must emit nosniff header: {}",
            r_ok
        );
        assert!(
            r_ok_lc.contains("x-frame-options: deny"),
            "Must emit X-Frame-Options: DENY: {}",
            r_ok
        );
        assert!(
            r_ok_lc.contains("referrer-policy: no-referrer"),
            "Must emit Referrer-Policy: no-referrer: {}",
            r_ok
        );

        // 4. Local browser Origin preflight -> 204 No Content reflecting exact localhost origin
        let r_opt = send_raw_http(addr, &format!("OPTIONS /mcp HTTP/1.1\r\nHost: {}\r\nOrigin: http://localhost:7860\r\nConnection: close\r\n\r\n", addr)).await;
        assert!(
            r_opt.starts_with("HTTP/1.1 204"),
            "Local OPTIONS must succeed: {}",
            r_opt
        );
        assert!(
            r_opt
                .to_lowercase()
                .contains("access-control-allow-origin: http://localhost:7860"),
            "Must reflect exact local origin: {}",
            r_opt
        );

        srv.abort();
        let _ = fs::remove_dir_all(&tmp);
    }

    #[tokio::test]
    async fn test_security_allow_remote_and_auth_token_switch() {
        let tmp = std::env::temp_dir().join(format!("ouranix_sec_remote_{}", now_unix()));
        let st = make_security_state(true, Some("s3cr3t-tok".to_string()), &tmp);
        let app = build_router(st);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let srv = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        // 1. Remote Host + Origin WITHOUT token -> 401 Unauthorized
        let r_unauth = send_raw_http(addr, "GET /mcp HTTP/1.1\r\nHost: lan-box.internal:7860\r\nOrigin: https://studio.internal\r\nConnection: close\r\n\r\n").await;
        assert!(
            r_unauth.starts_with("HTTP/1.1 401"),
            "Remote without token must be 401: {}",
            r_unauth
        );

        // 2. Remote Host + Origin WITH Bearer token -> 200 OK + reflected Origin
        let r_auth = send_raw_http(addr, "GET /mcp HTTP/1.1\r\nHost: lan-box.internal:7860\r\nOrigin: https://studio.internal\r\nAuthorization: Bearer s3cr3t-tok\r\nConnection: close\r\n\r\n").await;
        assert!(
            r_auth.starts_with("HTTP/1.1 200"),
            "Remote with valid Bearer token must succeed: {}",
            r_auth
        );
        assert!(
            r_auth
                .to_lowercase()
                .contains("access-control-allow-origin: https://studio.internal"),
            "Must reflect allowed remote origin: {}",
            r_auth
        );

        // 2b. Query `?token=` MUST be REJECTED (401 + QUERY_TOKEN_REMOVED) on ALL endpoints (header/cookie-only!)
        let r_q_mcp = send_raw_http(addr, "GET /mcp?token=s3cr3t-tok HTTP/1.1\r\nHost: lan-box.internal:7860\r\nConnection: close\r\n\r\n").await;
        let r_q_mcp_lc = r_q_mcp.to_lowercase();
        assert!(
            r_q_mcp.starts_with("HTTP/1.1 401"),
            "Query ?token= on /mcp must be rejected with 401 (header-only): {}",
            r_q_mcp
        );
        assert!(
            r_q_mcp_lc.contains("deprecation: true") && r_q_mcp.contains("QUERY_TOKEN_REMOVED"),
            "Query ?token= rejection must carry Deprecation header & QUERY_TOKEN_REMOVED code: {}",
            r_q_mcp
        );
        let r_q_api = send_raw_http(addr, "GET /api/worlds?token=s3cr3t-tok HTTP/1.1\r\nHost: lan-box.internal:7860\r\nConnection: close\r\n\r\n").await;
        assert!(
            r_q_api.starts_with("HTTP/1.1 401"),
            "Query ?token= on /api/worlds must be rejected with 401: {}",
            r_q_api
        );

        // 3. Removed legacy `GET /?token=` & `GET /manual?token=` MUST be rejected with 401 (NO Set-Cookie!)
        let r_ui_tok = send_raw_http(addr, "GET /?token=s3cr3t-tok HTTP/1.1\r\nHost: lan-box.internal:7860\r\nConnection: close\r\n\r\n").await;
        let r_ui_tok_lc = r_ui_tok.to_lowercase();
        assert!(
            r_ui_tok.starts_with("HTTP/1.1 401"),
            "Removed GET /?token= must return 401 Unauthorized: {}",
            r_ui_tok
        );
        assert!(
            r_ui_tok.contains("QUERY_TOKEN_REMOVED") && !r_ui_tok_lc.contains("set-cookie:"),
            "Removed GET /?token= must emit QUERY_TOKEN_REMOVED and NEVER set a cookie: {}",
            r_ui_tok
        );
        let r_man_tok = send_raw_http(addr, "GET /manual?token=s3cr3t-tok HTTP/1.1\r\nHost: lan-box.internal:7860\r\nConnection: close\r\n\r\n").await;
        assert!(
            r_man_tok.starts_with("HTTP/1.1 401")
                && !r_man_tok.to_lowercase().contains("set-cookie:"),
            "Removed GET /manual?token= must return 401 and NEVER set a cookie: {}",
            r_man_tok
        );

        // 3b. One-time short-TTL exchange code flow (`POST /api/auth/exchange` -> `GET /?code=<nonce>`)
        // Unauthenticated mint MUST fail with 401
        let r_ex_unauth = send_raw_http(
            addr,
            "POST /api/auth/exchange HTTP/1.1\r\nHost: lan-box.internal:7860\r\nContent-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}",
        )
        .await;
        assert!(
            r_ex_unauth.starts_with("HTTP/1.1 401"),
            "Unauthenticated POST /api/auth/exchange must be 401: {}",
            r_ex_unauth
        );
        // Authenticated mint via Bearer header succeeds and returns a 48-char one-time code
        let r_ex = send_raw_http(
            addr,
            "POST /api/auth/exchange HTTP/1.1\r\nHost: lan-box.internal:7860\r\nAuthorization: Bearer s3cr3t-tok\r\nContent-Type: application/json\r\nContent-Length: 15\r\nConnection: close\r\n\r\n{\"ttl_secs\":30}",
        )
        .await;
        assert!(
            r_ex.starts_with("HTTP/1.1 200")
                && r_ex.to_lowercase().contains("cache-control: no-store"),
            "Authenticated POST /api/auth/exchange must return 200 no-store: {}",
            r_ex
        );
        let ex_body = r_ex.split("\r\n\r\n").nth(1).unwrap_or("");
        let ex_json: Value = serde_json::from_str(ex_body).expect("parse exchange json");
        let code1 = ex_json["code"].as_str().expect("exchange code").to_string();
        assert_eq!(code1.len(), 48);
        assert_eq!(ex_json["expires_in_secs"].as_u64(), Some(30));

        // First redemption via `GET /?code=<nonce>` -> 303 See Other to `/` + HttpOnly cookie + no-store
        let r_ui_code = send_raw_http(
            addr,
            &format!(
                "GET /?code={} HTTP/1.1\r\nHost: lan-box.internal:7860\r\nConnection: close\r\n\r\n",
                code1
            ),
        )
        .await;
        let r_ui_code_lc = r_ui_code.to_lowercase();
        assert!(
            r_ui_code.starts_with("HTTP/1.1 303"),
            "Valid GET /?code= must 303-redirect to /: {}",
            r_ui_code
        );
        assert!(
            r_ui_code_lc.contains("location: /")
                && r_ui_code_lc.contains(
                    "set-cookie: ouranix_token=s3cr3t-tok; path=/; httponly; samesite=lax"
                )
                && r_ui_code_lc.contains("cache-control: no-store"),
            "GET /?code= must set HttpOnly cookie, no-store, and strip query via 303: {}",
            r_ui_code
        );

        // Second redemption (replay!) MUST fail with 401 INVALID_OR_EXPIRED_EXCHANGE_CODE
        let r_replay = send_raw_http(
            addr,
            &format!(
                "GET /?code={} HTTP/1.1\r\nHost: lan-box.internal:7860\r\nConnection: close\r\n\r\n",
                code1
            ),
        )
        .await;
        assert!(
            r_replay.starts_with("HTTP/1.1 401")
                && r_replay.contains("INVALID_OR_EXPIRED_EXCHANGE_CODE")
                && !r_replay.to_lowercase().contains("set-cookie:"),
            "Replayed one-time code must be rejected with 401: {}",
            r_replay
        );

        // Mint a second code and redeem it via `POST /api/auth/session` with `{"code":"..."}`
        let r_ex2 = send_raw_http(
            addr,
            "POST /api/auth/exchange HTTP/1.1\r\nHost: lan-box.internal:7860\r\nAuthorization: Bearer s3cr3t-tok\r\nConnection: close\r\n\r\n",
        )
        .await;
        let ex2_json: Value =
            serde_json::from_str(r_ex2.split("\r\n\r\n").nth(1).unwrap_or("")).unwrap();
        let code2 = ex2_json["code"].as_str().unwrap().to_string();
        let sess_code_body = format!(r#"{{"code":"{}"}}"#, code2);
        let r_sess_code = send_raw_http(
            addr,
            &format!(
                "POST /api/auth/session HTTP/1.1\r\nHost: lan-box.internal:7860\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                sess_code_body.len(),
                sess_code_body
            ),
        )
        .await;
        assert!(
            r_sess_code.starts_with("HTTP/1.1 200")
                && r_sess_code
                    .to_lowercase()
                    .contains("set-cookie: ouranix_token=s3cr3t-tok"),
            "POST /api/auth/session with valid one-time code must set HttpOnly cookie: {}",
            r_sess_code
        );
        // Replay code2 via POST /api/auth/session must also fail with 401
        let r_sess_code_replay = send_raw_http(
            addr,
            &format!(
                "POST /api/auth/session HTTP/1.1\r\nHost: lan-box.internal:7860\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                sess_code_body.len(),
                sess_code_body
            ),
        )
        .await;
        assert!(
            r_sess_code_replay.starts_with("HTTP/1.1 401")
                && r_sess_code_replay.contains("INVALID_OR_EXPIRED_EXCHANGE_CODE"),
            "Replayed code on POST /api/auth/session must be rejected: {}",
            r_sess_code_replay
        );

        // 4. POST /api/auth/session sets HttpOnly cookie cleanly without putting token in any URL
        let sess_body = r#"{"token":"s3cr3t-tok"}"#;
        let r_sess = send_raw_http(
            addr,
            &format!(
                "POST /api/auth/session HTTP/1.1\r\nHost: lan-box.internal:7860\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                sess_body.len(),
                sess_body
            ),
        ).await;
        assert!(
            r_sess.starts_with("HTTP/1.1 200"),
            "POST /api/auth/session with valid token must succeed: {}",
            r_sess
        );
        assert!(
            r_sess
                .to_lowercase()
                .contains("set-cookie: ouranix_token=s3cr3t-tok"),
            "Session login must set HttpOnly cookie: {}",
            r_sess
        );

        srv.abort();
        let _ = fs::remove_dir_all(&tmp);

        // 5. `--allow-remote` WITHOUT `--auth-token` must STILL block arbitrary cross-origin browser requests!
        let tmp2 = std::env::temp_dir().join(format!("ouranix_sec_remote_notok_{}", now_unix()));
        let st2 = make_security_state(true, None, &tmp2);
        let app2 = build_router(st2);
        let l2 = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr2 = l2.local_addr().unwrap();
        let srv2 = tokio::spawn(async move {
            let _ = axum::serve(l2, app2).await;
        });

        let r_evil = send_raw_http(addr2, "GET /mcp HTTP/1.1\r\nHost: 192.168.1.10:7860\r\nOrigin: https://evil.example\r\nConnection: close\r\n\r\n").await;
        assert!(
            r_evil.starts_with("HTTP/1.1 403"),
            "Unauthenticated --allow-remote MUST block third-party cross-origin: {}",
            r_evil
        );
        assert!(
            !r_evil
                .to_lowercase()
                .contains("access-control-allow-origin: https://evil.example"),
            "Must NOT reflect evil origin: {}",
            r_evil
        );

        let r_same = send_raw_http(addr2, "GET /mcp HTTP/1.1\r\nHost: 192.168.1.10:7860\r\nOrigin: http://192.168.1.10:7860\r\nConnection: close\r\n\r\n").await;
        assert!(
            r_same.starts_with("HTTP/1.1 200"),
            "Same-origin LAN UI must still work: {}",
            r_same
        );

        srv2.abort();
        let _ = fs::remove_dir_all(&tmp2);
    }

    #[test]
    fn test_auth_exchange_store_expiry_single_use_and_bound() {
        let mut store = AuthExchangeStore::new();
        // Expired entry is never accepted
        let past = std::time::Instant::now()
            .checked_sub(std::time::Duration::from_secs(5))
            .unwrap_or_else(std::time::Instant::now);
        store.insert_with_expiry_for_test("expired-nonce-123".to_string(), past);
        assert!(!store.consume("expired-nonce-123"));

        // Minted code succeeds exactly once, TTL is clamped to [5, 300]
        let (c_min, ttl_min) = store.mint(1);
        assert_eq!(ttl_min, 5);
        assert_eq!(c_min.len(), 48);
        assert!(store.consume(&c_min));
        assert!(
            !store.consume(&c_min),
            "second consume must fail (single-use)"
        );

        let (c_max, ttl_max) = store.mint(9999);
        assert_eq!(ttl_max, 300);
        assert!(store.consume(&c_max));
        assert!(!store.consume(""));
    }

    #[test]
    fn test_parking_lot_locks_never_poison_after_panic_unwind() {
        let tmp = std::env::temp_dir().join(format!("ouranix_nopoison_{}", now_unix()));
        let st = make_security_state(false, None, &tmp);
        let wf = st.workflows.get_or_create(Some("poison_test"), None);
        let world_arc = wf.world.clone();

        // Simulate a request panicking while holding `world.write()`!
        let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
            let mut w = world_arc.write();
            let sid = w.palette.get_or_insert("stone");
            w.set_id(0, 64, 0, sid);
            panic!("simulated handler panic while holding write lock");
        }));
        assert!(panicked.is_err(), "Simulated panic must unwind cleanly");

        // Subsequent reads & writes on the SAME world lock MUST succeed (no PoisonError cascade!)
        {
            let w = wf.world.read();
            assert_ne!(w.get_id(0, 64, 0), 0);
        }
        {
            let mut w = wf.world.write();
            let bid = w.palette.get_or_insert("bricks");
            w.set_id(1, 64, 0, bid);
            assert_eq!(w.get_id(1, 64, 0), bid);
        }
        let _ = fs::remove_dir_all(&tmp);
    }

    #[tokio::test]
    async fn test_ouranix_legacy_ouranos_backward_compatibility() {
        let tmp = std::env::temp_dir().join(format!("ouranix_compat_{}", now_unix()));
        let st = make_security_state(true, Some("compat-tok".to_string()), &tmp);

        // 1. Legacy MCP tool prefix `ouranos_world_info` silently dispatches to `ouranix_world_info`
        let res =
            crate::mcp::execute_tool(st.clone(), "ouranos_world_info", &json!({}), None).await;
        assert!(
            res.is_ok(),
            "Legacy ouranos_* tool alias must succeed: {:?}",
            res
        );

        // 2. Legacy header `X-Ouranos-Token` and cookie `ouranos_token` authenticate cleanly
        let mut h_hdr = HeaderMap::new();
        h_hdr.insert("x-ouranos-token", HeaderValue::from_static("compat-tok"));
        assert!(request_has_valid_token(&h_hdr, None, "compat-tok"));
        let mut h_ck = HeaderMap::new();
        h_ck.insert(
            header::COOKIE,
            HeaderValue::from_static("ouranos_token=compat-tok"),
        );
        assert!(request_has_valid_token(&h_ck, None, "compat-tok"));

        // 3. Legacy `.ouranos` world snapshot loads seamlessly after saving and renaming to `.ouranos`
        let wf = st
            .workflows
            .get_or_create(Some("legacy_proj"), Some("LegacyCastle"));
        {
            let mut w = wf.world.write();
            let sid = w.palette.get_or_insert("gold_block");
            w.set_id(3, 65, 3, sid);
        }
        st.workflows.save_workflow(Some("legacy_proj")).unwrap();
        let new_file = tmp.join("projects").join("legacy_proj.ouranix");
        let old_file = tmp.join("projects").join("legacy_proj.ouranos");
        assert!(new_file.is_file());
        fs::rename(&new_file, &old_file).unwrap();
        // Reload from fresh WorkflowManager pointing at same projects dir (only `.ouranos` exists!)
        let wf_mgr2 =
            WorkflowManager::init(st.assets_dir.clone(), tmp.join("projects"), st.mods.clone());
        let loaded = wf_mgr2.get_or_create(Some("legacy_proj"), None);
        assert_ne!(
            loaded.world.read().get_id(3, 65, 3),
            0,
            "Legacy .ouranos file must load cleanly!"
        );

        let _ = fs::remove_dir_all(&tmp);
    }

    #[tokio::test]
    async fn test_client_jar_fallback_api_upload_and_rescan() {
        use std::io::Write;
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use zip::ZipWriter;
        use zip::write::SimpleFileOptions;

        let tmp = std::env::temp_dir().join(format!(
            "ouranix_cj_api_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let tmp_assets = tmp.join("assets");
        fs::create_dir_all(&tmp_assets).unwrap();
        let src_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        fs::copy(
            src_root.join("assets").join("atlas_meta.json"),
            tmp_assets.join("atlas_meta.json"),
        )
        .unwrap();

        // Build an isolated ModRegistry backed ONLY by tmp/assets + tmp/client_jars (empty, OS auto-scan off!)
        let mods = Arc::new(crate::lock_order::ModsRwLock::new(
            crate::mods::ModRegistry::init_with_auto_mc_jar(
                tmp_assets.clone(),
                tmp.join("mods"),
                false,
            ),
        ));
        let lib = Arc::new(crate::lock_order::LibraryRwLock::new(
            crate::library::AssetLibrary::init(tmp.join("library"), tmp_assets.clone(), None),
        ));
        let wf = WorkflowManager::init(tmp_assets.clone(), tmp.join("projects"), mods.clone());
        let st = Arc::new(AppState {
            workflows: wf,
            mods,
            library: lib,
            prompt_perturb: Arc::new(parking_lot::RwLock::new(
                crate::micro_details::PromptPerturbConfig::default(),
            )),
            user_config: Arc::new(parking_lot::RwLock::new(OuranixUserConfig::default())),
            config_path: tmp.join("ouranix_config.json"),
            sse_sessions: Arc::new(parking_lot::RwLock::new(HashMap::new())),
            studio_jobs: Arc::new(parking_lot::RwLock::new(HashMap::new())),
            assets_dir: tmp_assets.clone(),
            exports_dir: tmp.join("exports"),
            web_dir: src_root.join("web"),
            port: 0,
            tcp_port: 0,
            allow_remote: false,
            trusted_proxy: false,
            auth_token: None,
            audit_log: Arc::new(crate::audit_log::AuditLogger::noop()),
            http_inflight_sem: Arc::new(tokio::sync::Semaphore::new(DEFAULT_HTTP_MAX_CONCURRENT)),
            http_rate_limiter: Arc::new(parking_lot::Mutex::new(HttpRateLimiter::for_mode(false))),
            tcp_part_ledger: Arc::new(crate::tcp_weak::TcpPartLedger::new()),
            capture_dedup: Arc::new(crate::mcp::CaptureDedupCache::new()),
            weak_ledger: Arc::new(crate::weak_mode::WeakLedger::new()),
            mutation_ledger: Arc::new(crate::mcp::MutationLedger::new()),
            auth_exchange: Arc::new(parking_lot::Mutex::new(AuthExchangeStore::new())),
        });
        let app = build_router(st.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let srv = tokio::spawn(async move {
            let _ = axum::serve(
                listener,
                app.into_make_service_with_connect_info::<std::net::SocketAddr>(),
            )
            .await;
        });

        let parse_http_json = |raw: &str| -> (u16, Value) {
            let (head, body) = raw.split_once("\r\n\r\n").unwrap_or((raw, "{}"));
            let status = head
                .lines()
                .next()
                .and_then(|l| l.split_whitespace().nth(1))
                .and_then(|s| s.parse::<u16>().ok())
                .unwrap_or(0);
            let v = serde_json::from_str::<Value>(body).unwrap_or(json!({}));
            (status, v)
        };

        // 1) Initial GET /api/info MUST report procedural fallback + client_jars_dir!
        let r1 = send_raw_http(
            addr,
            "GET /api/info HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n",
        )
        .await;
        let (st1, j1) = parse_http_json(&r1);
        assert_eq!(st1, 200, "GET /api/info failed: {}", r1);
        assert_eq!(
            j1["atlas"]["is_fallback"],
            json!(true),
            "Expected procedural fallback before JAR import: {}",
            j1
        );
        assert!(
            j1["atlas"]["client_jars_dir"]
                .as_str()
                .unwrap_or("")
                .ends_with("client_jars"),
            "Expected client_jars_dir to end with client_jars: {}",
            j1["atlas"]
        );

        // 2) POST /api/client_jar/rescan on empty client_jars/ stays in fallback cleanly
        let r2 = send_raw_http(
            addr,
            "POST /api/client_jar/rescan HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
        )
        .await;
        let (st2, j2) = parse_http_json(&r2);
        assert_eq!(st2, 200);
        assert_eq!(j2["ok"], json!(true));
        assert_eq!(j2["is_fallback"], json!(true));

        // 2b) POST /api/client_jar/auto-download WITHOUT EULA consent MUST return 400 Bad Request without network I/O
        let eula_denied_body = r#"{"eula_accepted":false,"mc_version":"1.21.11"}"#;
        let r_eula = send_raw_http(
            addr,
            &format!(
                "POST /api/client_jar/auto-download HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                eula_denied_body.len(),
                eula_denied_body
            ),
        )
        .await;
        let (st_eula, j_eula) = parse_http_json(&r_eula);
        assert_eq!(
            st_eula, 400,
            "Auto-download must require explicit EULA acceptance: {}",
            r_eula
        );
        assert_eq!(j_eula["ok"], json!(false));
        assert_eq!(
            j_eula["eula_url"],
            json!(crate::client_jar_download::MINECRAFT_EULA_URL)
        );

        // 3) POST invalid bytes to /api/client_jar/upload -> HTTP 400 and does NOT save garbage
        let bad_body = b"not-a-minecraft-jar";
        let r_bad = send_raw_http(
            addr,
            &format!(
                "POST /api/client_jar/upload?name=bad.jar HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                bad_body.len(),
                std::str::from_utf8(bad_body).unwrap()
            ),
        )
        .await;
        let (st_bad, j_bad) = parse_http_json(&r_bad);
        assert_eq!(st_bad, 400, "Invalid JAR must be rejected: {}", r_bad);
        assert_eq!(j_bad["ok"], json!(false));
        assert!(!tmp.join("client_jars").join("bad.jar").exists());

        // 4) Build a valid synthetic minimal Minecraft client JAR (>= 64 matched 16x16 block PNGs including stone.png)
        let meta_json: Value =
            serde_json::from_str(&fs::read_to_string(tmp_assets.join("atlas_meta.json")).unwrap())
                .unwrap();
        let blocks = meta_json["blocks"].as_object().unwrap();
        let mut png_buf = Vec::new();
        let mut img = image::RgbaImage::new(16, 16);
        for p in img.pixels_mut() {
            *p = image::Rgba([0x44, 0x88, 0xCC, 0xFF]);
        }
        image::DynamicImage::ImageRgba8(img)
            .write_to(
                &mut std::io::Cursor::new(&mut png_buf),
                image::ImageFormat::Png,
            )
            .unwrap();
        let mut jar_buf = std::io::Cursor::new(Vec::new());
        {
            let mut zw = ZipWriter::new(&mut jar_buf);
            let opts =
                SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
            zw.start_file("assets/minecraft/textures/block/stone.png", opts)
                .unwrap();
            zw.write_all(&png_buf).unwrap();
            let mut added = 1usize;
            for (k, v) in blocks {
                let top = v["top"].as_u64().unwrap_or(0);
                let side = v["side"].as_u64().unwrap_or(1);
                let bot = v["bottom"].as_u64().unwrap_or(2);
                if k == "stone" || top != side || side != bot || added >= 160 {
                    continue;
                }
                if k.ends_with("_stairs")
                    || k.ends_with("_slab")
                    || k.ends_with("_wall")
                    || k.ends_with("_fence")
                    || k.ends_with("_gate")
                    || k.ends_with("_button")
                    || k.ends_with("_pressure_plate")
                    || k.ends_with("_carpet")
                    || k.ends_with("_pane")
                {
                    continue;
                }
                zw.start_file(format!("assets/minecraft/textures/block/{}.png", k), opts)
                    .unwrap();
                zw.write_all(&png_buf).unwrap();
                added += 1;
            }
            zw.finish().unwrap();
        }
        let jar_bytes = jar_buf.into_inner();

        // 5) POST synthetic client JAR to /api/client_jar/upload?name=1.21.11.jar
        let mut s = tokio::net::TcpStream::connect(addr).await.unwrap();
        let hdr = format!(
            "POST /api/client_jar/upload?name=1.21.11.jar HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            jar_bytes.len()
        );
        s.write_all(hdr.as_bytes()).await.unwrap();
        s.write_all(&jar_bytes).await.unwrap();
        s.flush().await.unwrap();
        let mut resp_bytes = Vec::new();
        let _ = s.read_to_end(&mut resp_bytes).await;
        let r3 = String::from_utf8_lossy(&resp_bytes).into_owned();
        let (st3, j3) = parse_http_json(&r3);
        assert_eq!(st3, 200, "Valid client JAR upload must succeed: {}", r3);
        assert_eq!(j3["ok"], json!(true));
        assert_eq!(
            j3["is_fallback"],
            json!(false),
            "Must leave fallback after JAR upload: {}",
            j3
        );
        assert!(
            tmp.join("client_jars").join("1.21.11.jar").is_file(),
            "Uploaded JAR must be saved into client_jars/"
        );

        // 6) Subsequent GET /api/info MUST report atlas.is_fallback == false!
        let r4 = send_raw_http(
            addr,
            "GET /api/info HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n",
        )
        .await;
        let (st4, j4) = parse_http_json(&r4);
        assert_eq!(st4, 200);
        assert_eq!(
            j4["atlas"]["is_fallback"],
            json!(false),
            "GET /api/info must reflect loaded client JAR: {}",
            j4["atlas"]
        );

        srv.abort();
        let _ = fs::remove_dir_all(&tmp);
    }

    #[tokio::test]
    async fn test_http_rate_limit_concurrency_semaphore_audit_log_and_confined_local_path() {
        let tmp = std::env::temp_dir().join(format!(
            "ouranix_ops_hardening_{}_{}",
            std::process::id(),
            now_unix()
        ));
        let _ = fs::remove_dir_all(&tmp);
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let assets = root.join("assets");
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
        let wf = WorkflowManager::init(assets.clone(), tmp.join("projects"), mods.clone());
        let audit_path = tmp.join("audit.jsonl");

        // Tight rate limit (burst=4, refill=0.05/s) + tight concurrency semaphore (1 permit) for deterministic testing
        let sem = Arc::new(tokio::sync::Semaphore::new(1));
        let st = Arc::new(AppState {
            workflows: wf,
            mods,
            library: lib,
            prompt_perturb: Arc::new(parking_lot::RwLock::new(
                crate::micro_details::PromptPerturbConfig::default(),
            )),
            user_config: Arc::new(parking_lot::RwLock::new(OuranixUserConfig::default())),
            config_path: tmp.join("ouranix_config.json"),
            sse_sessions: Arc::new(parking_lot::RwLock::new(HashMap::new())),
            studio_jobs: Arc::new(parking_lot::RwLock::new(HashMap::new())),
            assets_dir: assets,
            exports_dir: tmp.join("exports"),
            web_dir: root.join("web"),
            port: 0,
            tcp_port: 0,
            allow_remote: false,
            trusted_proxy: false,
            auth_token: None,
            audit_log: Arc::new(crate::audit_log::AuditLogger::new(audit_path.clone())),
            http_inflight_sem: sem.clone(),
            http_rate_limiter: Arc::new(parking_lot::Mutex::new(HttpRateLimiter::new(0.05, 4.0))),
            tcp_part_ledger: Arc::new(crate::tcp_weak::TcpPartLedger::new()),
            capture_dedup: Arc::new(crate::mcp::CaptureDedupCache::new()),
            weak_ledger: Arc::new(crate::weak_mode::WeakLedger::new()),
            mutation_ledger: Arc::new(crate::mcp::MutationLedger::new()),
            auth_exchange: Arc::new(parking_lot::Mutex::new(AuthExchangeStore::new())),
        });

        let app = build_router(st.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let srv = tokio::spawn(async move {
            let _ = axum::serve(
                listener,
                app.into_make_service_with_connect_info::<std::net::SocketAddr>(),
            )
            .await;
        });

        // 1. Confined local_path rejection over HTTP (/api/mods/import & /api/resource_pack/upload)
        let r_mod = send_raw_http(
            addr,
            "POST /api/mods/import?local_path=..%2Fescape.jar HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
        )
        .await;
        assert!(
            r_mod.starts_with("HTTP/1.1 400"),
            "Traversal mod local_path must be 400: {}",
            r_mod
        );

        let r_rp = send_raw_http(
            addr,
            "POST /api/resource_pack/upload?local_path=..%2Fescape.zip HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
        )
        .await;
        assert!(
            r_rp.starts_with("HTTP/1.1 400"),
            "Traversal resource_pack local_path must be 400: {}",
            r_rp
        );

        // 2. HTTP concurrency Semaphore saturation -> 503 Service Unavailable + Retry-After: 1
        let held_permit = sem
            .clone()
            .try_acquire_owned()
            .expect("Must acquire sole permit");
        let r_busy = send_raw_http(
            addr,
            "GET /api/info HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n",
        )
        .await;
        assert!(
            r_busy.starts_with("HTTP/1.1 503"),
            "Saturated concurrency semaphore must return 503: {}",
            r_busy
        );
        assert!(
            r_busy.to_ascii_lowercase().contains("retry-after: 1"),
            "503 must include Retry-After: {}",
            r_busy
        );
        drop(held_permit);

        // 3. After releasing permit, request succeeds (4th burst token), then 5th request hits 429 Too Many Requests
        let r_ok = send_raw_http(
            addr,
            "GET /api/info HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n",
        )
        .await;
        assert!(
            r_ok.starts_with("HTTP/1.1 200"),
            "Request after permit release must return 200: {}",
            r_ok
        );

        let r_429 = send_raw_http(
            addr,
            "GET /api/info HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n",
        )
        .await;
        assert!(
            r_429.starts_with("HTTP/1.1 429"),
            "Exhausted rate limiter must return 429: {}",
            r_429
        );
        assert!(
            r_429.to_ascii_lowercase().contains("retry-after:"),
            "429 must include Retry-After: {}",
            r_429
        );

        // 4. MCP tool call writes structured audit record with secret redaction
        let _ = crate::mcp::execute_tool(
            st.clone(),
            "ouranix_list_worlds",
            &json!({ "agent_id": "audit-agent", "secret_token": "leak-me-not" }),
            None,
        )
        .await
        .unwrap();

        // 5. Inspect audit.jsonl: verify HTTP mutating + busy + rate_limited + MCP tool call!
        let audit_raw = fs::read_to_string(&audit_path).expect("audit.jsonl must be created");
        assert!(
            !audit_raw.contains("leak-me-not"),
            "MCP secret args must be redacted in audit.jsonl"
        );
        let entries: Vec<Value> = audit_raw
            .lines()
            .map(|l| serde_json::from_str::<Value>(l).expect("Valid JSONL line"))
            .collect();
        assert!(entries.iter().any(|e| e["channel"] == "http"
            && e["op"] == "POST /api/mods/import"
            && e["status"] == "error"));
        assert!(entries.iter().any(|e| e["channel"] == "http"
            && e["op"] == "POST /api/resource_pack/upload"
            && e["status"] == "error"));
        assert!(
            entries
                .iter()
                .any(|e| e["channel"] == "http" && e["status"] == "busy")
        );
        assert!(
            entries
                .iter()
                .any(|e| e["channel"] == "http" && e["status"] == "rate_limited")
        );
        assert!(entries.iter().any(|e| e["channel"] == "mcp"
            && e["actor"] == "audit-agent"
            && e["op"] == "ouranix_list_worlds"
            && e["status"] == "ok"
            && e["args_summary"]["secret_token"] == "[REDACTED]"));

        srv.abort();
        let _ = fs::remove_dir_all(&tmp);
    }

    #[tokio::test]
    async fn test_rate_limit_blocks_xff_and_session_spoofing_and_honors_trusted_proxy() {
        use std::net::{IpAddr, Ipv4Addr, SocketAddr};

        let tmp = std::env::temp_dir().join(format!(
            "ouranix_xff_rl_{}_{}",
            std::process::id(),
            now_unix()
        ));
        let _ = fs::remove_dir_all(&tmp);
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let assets = root.join("assets");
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

        // A. Direct --allow-remote WITHOUT --trusted-proxy: rotating X-Forwarded-For & Mcp-Session-Id MUST NOT bypass rate limit!
        let st_direct = Arc::new(AppState {
            workflows: WorkflowManager::init(assets.clone(), tmp.join("projects_a"), mods.clone()),
            mods: mods.clone(),
            library: lib.clone(),
            prompt_perturb: Arc::new(parking_lot::RwLock::new(
                crate::micro_details::PromptPerturbConfig::default(),
            )),
            user_config: Arc::new(parking_lot::RwLock::new(OuranixUserConfig::default())),
            config_path: tmp.join("cfg_a.json"),
            sse_sessions: Arc::new(parking_lot::RwLock::new(HashMap::new())),
            studio_jobs: Arc::new(parking_lot::RwLock::new(HashMap::new())),
            assets_dir: assets.clone(),
            exports_dir: tmp.join("exports_a"),
            web_dir: root.join("web"),
            port: 0,
            tcp_port: 0,
            allow_remote: true,
            trusted_proxy: false,
            auth_token: None,
            audit_log: Arc::new(crate::audit_log::AuditLogger::noop()),
            http_inflight_sem: Arc::new(tokio::sync::Semaphore::new(DEFAULT_HTTP_MAX_CONCURRENT)),
            http_rate_limiter: Arc::new(parking_lot::Mutex::new(HttpRateLimiter::new(0.05, 2.0))),
            tcp_part_ledger: Arc::new(crate::tcp_weak::TcpPartLedger::new()),
            capture_dedup: Arc::new(crate::mcp::CaptureDedupCache::new()),
            weak_ledger: Arc::new(crate::weak_mode::WeakLedger::new()),
            mutation_ledger: Arc::new(crate::mcp::MutationLedger::new()),
            auth_exchange: Arc::new(parking_lot::Mutex::new(AuthExchangeStore::new())),
        });
        let listener_a = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr_a = listener_a.local_addr().unwrap();
        let app_a = build_router(st_direct.clone());
        let srv_a = tokio::spawn(async move {
            let _ = axum::serve(
                listener_a,
                app_a.into_make_service_with_connect_info::<SocketAddr>(),
            )
            .await;
        });

        for (idx, (xff, sid, expect)) in [
            ("10.0.0.1", "sess-1", "HTTP/1.1 200"),
            ("10.0.0.2", "sess-2", "HTTP/1.1 200"),
            ("10.0.0.3", "sess-3", "HTTP/1.1 429"),
        ]
        .into_iter()
        .enumerate()
        {
            let r = send_raw_http(
                addr_a,
                &format!(
                    "GET /api/info HTTP/1.1\r\nHost: 127.0.0.1\r\nX-Forwarded-For: {}\r\nMcp-Session-Id: {}\r\nConnection: close\r\n\r\n",
                    xff, sid
                ),
            )
            .await;
            assert!(
                r.starts_with(expect),
                "Direct mode req #{} expected {} despite spoofed XFF/session, got:\n{}",
                idx + 1,
                expect,
                r
            );
        }
        srv_a.abort();

        // B. With --trusted-proxy behind loopback proxy: rightmost XFF hop keys the bucket;
        // prepending fake leftmost XFF IPs MUST NOT bypass the bucket, while a distinct real client gets its own bucket.
        let st_proxy = Arc::new(AppState {
            workflows: WorkflowManager::init(assets.clone(), tmp.join("projects_b"), mods.clone()),
            mods,
            library: lib,
            prompt_perturb: Arc::new(parking_lot::RwLock::new(
                crate::micro_details::PromptPerturbConfig::default(),
            )),
            user_config: Arc::new(parking_lot::RwLock::new(OuranixUserConfig::default())),
            config_path: tmp.join("cfg_b.json"),
            sse_sessions: Arc::new(parking_lot::RwLock::new(HashMap::new())),
            studio_jobs: Arc::new(parking_lot::RwLock::new(HashMap::new())),
            assets_dir: assets,
            exports_dir: tmp.join("exports_b"),
            web_dir: root.join("web"),
            port: 0,
            tcp_port: 0,
            allow_remote: true,
            trusted_proxy: true,
            auth_token: None,
            audit_log: Arc::new(crate::audit_log::AuditLogger::noop()),
            http_inflight_sem: Arc::new(tokio::sync::Semaphore::new(DEFAULT_HTTP_MAX_CONCURRENT)),
            http_rate_limiter: Arc::new(parking_lot::Mutex::new(HttpRateLimiter::new(0.05, 2.0))),
            tcp_part_ledger: Arc::new(crate::tcp_weak::TcpPartLedger::new()),
            capture_dedup: Arc::new(crate::mcp::CaptureDedupCache::new()),
            weak_ledger: Arc::new(crate::weak_mode::WeakLedger::new()),
            mutation_ledger: Arc::new(crate::mcp::MutationLedger::new()),
            auth_exchange: Arc::new(parking_lot::Mutex::new(AuthExchangeStore::new())),
        });
        let listener_b = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr_b = listener_b.local_addr().unwrap();
        let app_b = build_router(st_proxy.clone());
        let srv_b = tokio::spawn(async move {
            let _ = axum::serve(
                listener_b,
                app_b.into_make_service_with_connect_info::<SocketAddr>(),
            )
            .await;
        });

        let p1 = send_raw_http(addr_b, "GET /api/info HTTP/1.1\r\nHost: 127.0.0.1\r\nX-Forwarded-For: 203.0.113.10\r\nConnection: close\r\n\r\n").await;
        assert!(p1.starts_with("HTTP/1.1 200"), "Client A #1: {}", p1);
        let p2 = send_raw_http(addr_b, "GET /api/info HTTP/1.1\r\nHost: 127.0.0.1\r\nX-Forwarded-For: 1.2.3.4, 203.0.113.10\r\nConnection: close\r\n\r\n").await;
        assert!(p2.starts_with("HTTP/1.1 200"), "Client A #2: {}", p2);
        let p3 = send_raw_http(addr_b, "GET /api/info HTTP/1.1\r\nHost: 127.0.0.1\r\nX-Forwarded-For: 9.9.9.9, 203.0.113.10\r\nConnection: close\r\n\r\n").await;
        assert!(
            p3.starts_with("HTTP/1.1 429"),
            "Prepended fake leftmost XFF must still hit Client A's 429 bucket:\n{}",
            p3
        );
        let p_other = send_raw_http(addr_b, "GET /api/info HTTP/1.1\r\nHost: 127.0.0.1\r\nX-Forwarded-For: 198.51.100.7\r\nConnection: close\r\n\r\n").await;
        assert!(
            p_other.starts_with("HTTP/1.1 200"),
            "Distinct proxied client must have its own bucket:\n{}",
            p_other
        );
        srv_b.abort();

        // C. Even when trusted_proxy == true, a direct public (non-private) socket peer MUST NOT be allowed to spoof XFF!
        let mut h = HeaderMap::new();
        h.insert("x-forwarded-for", HeaderValue::from_static("10.1.2.3"));
        let pub_peer = SocketAddr::new(IpAddr::V4(Ipv4Addr::new(203, 0, 113, 55)), 54321);
        assert_eq!(
            super::super::security::rate_limit_client_key(&st_proxy, &h, Some(pub_peer)),
            "203.0.113.55"
        );

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_rate_limiter_key_rotation_cannot_evict_actively_throttled_client() {
        let mut lim = HttpRateLimiter::new(0.01, 2.0);
        // Exhaust attacker's bucket completely
        assert!(lim.check("198.51.100.99").is_ok());
        assert!(lim.check("198.51.100.99").is_ok());
        assert!(
            lim.check("198.51.100.99").is_err(),
            "Attacker must now be throttled"
        );

        // Flood 1500 distinct rotated client keys to overflow MAX_RATE_BUCKETS (1024)
        for i in 0..1500 {
            let _ = lim.check(&format!("203.0.113.{}", i));
        }

        // Attacker's bucket MUST NOT have been evicted or reset!
        assert!(
            lim.check("198.51.100.99").is_err(),
            "Rotating 1500 distinct keys must never evict or reset an actively throttled client"
        );
    }
}
