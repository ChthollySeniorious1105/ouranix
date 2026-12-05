use super::*;
use super::api_mcp_ws::extract_audit_markers;
use super::security::request_has_valid_token;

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
        let mk = |tool: &str, pos: [i32; 3], block: &str, radius: i32, mode: &str| crate::sculpt_tools::BrushApplyReq {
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
        };

        // 1) Place single block
        let (c1, d1, _) = crate::sculpt_tools::apply_voxel_brush_ex(&mut w, &mk("place", [0, 10, 0], "oak_stairs[facing=north,half=bottom]", 1, "all")).unwrap();
        assert_eq!(c1, 1);
        assert!(!d1.is_empty());
        let _ = crate::sculpt_tools::apply_voxel_brush_ex(&mut w, &mk("place", [1, 10, 0], "oak_stairs[facing=east,half=top]", 1, "all")).unwrap();
        let _ = crate::sculpt_tools::apply_voxel_brush_ex(&mut w, &mk("place", [2, 10, 0], "stone_bricks", 1, "all")).unwrap();

        // 2) Connected-surface replace MUST swap BOTH oak_stairs while preserving each stair's facing/half AND leave stone_bricks untouched!
        let (cr, _, _) = crate::sculpt_tools::apply_voxel_brush_ex(&mut w, &mk("replace_connected", [0, 10, 0], "deepslate_tile_stairs", 1, "all")).unwrap();
        assert_eq!(cr, 2);
        assert_eq!(w.palette.vis(w.get_id(0, 10, 0)).full_spec, "minecraft:deepslate_tile_stairs[facing=north,half=bottom]");
        assert_eq!(w.palette.vis(w.get_id(1, 10, 0)).full_spec, "minecraft:deepslate_tile_stairs[facing=east,half=top]");
        assert_eq!(w.palette.vis(w.get_id(2, 10, 0)).base_name, "stone_bricks");

        // 3) Sphere sculpt brush
        let (cs, _, _) = crate::sculpt_tools::apply_voxel_brush_ex(&mut w, &mk("sphere", [10, 10, 10], "calcite", 2, "air_only")).unwrap();
        assert!(cs >= 27);
        assert_eq!(w.palette.vis(w.get_id(10, 10, 10)).base_name, "calcite");

        // 4) Undo reverts sphere cleanly; Undo again reverts connected replace cleanly back to oak_stairs!
        assert!(w.undo().is_some());
        assert_eq!(w.get_id(10, 10, 10), 0);
        assert!(w.undo().is_some());
        assert_eq!(w.palette.vis(w.get_id(0, 10, 0)).full_spec, "minecraft:oak_stairs[facing=north,half=bottom]");
        assert!(w.redo().is_some());
        assert_eq!(w.palette.vis(w.get_id(0, 10, 0)).full_spec, "minecraft:deepslate_tile_stairs[facing=north,half=bottom]");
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

    fn make_security_state(allow_remote: bool, auth_token: Option<String>, tmp: &std::path::Path) -> Arc<AppState> {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let assets = root.join("assets");
        let mods = Arc::new(parking_lot::RwLock::new(crate::mods::ModRegistry::init(assets.clone(), tmp.join("mods"))));
        let lib = Arc::new(parking_lot::RwLock::new(crate::library::AssetLibrary::init(tmp.join("library"), assets.clone(), None)));
        let wf = WorkflowManager::init(assets.clone(), tmp.join("projects"), mods.clone());
        Arc::new(AppState {
            workflows: wf,
            mods,
            library: lib,
            prompt_perturb: Arc::new(parking_lot::RwLock::new(crate::micro_details::PromptPerturbConfig::default())),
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
            auth_token,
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
        let r_host = send_raw_http(addr, "GET /mcp HTTP/1.1\r\nHost: evil.attacker.example:7860\r\nConnection: close\r\n\r\n").await;
        assert!(r_host.starts_with("HTTP/1.1 403"), "Non-local Host must be 403: {}", r_host);
        let r_sub = send_raw_http(addr, "GET /mcp HTTP/1.1\r\nHost: evil.localhost:7860\r\nConnection: close\r\n\r\n").await;
        assert!(r_sub.starts_with("HTTP/1.1 403"), "Subdomain *.localhost Host must be 403: {}", r_sub);
        let r_empty = send_raw_http(addr, "GET /mcp HTTP/1.1\r\nHost: \r\nConnection: close\r\n\r\n").await;
        assert!(r_empty.starts_with("HTTP/1.1 403"), "Empty Host header must be 403: {}", r_empty);
        assert!(!super::super::security::is_local_hostname("sub.localhost"));

        // 2. Cross-site browser Origin header -> 403 Forbidden
        let r_orig = send_raw_http(addr, &format!("POST /mcp HTTP/1.1\r\nHost: {}\r\nOrigin: https://evil.example\r\nContent-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{{}}", addr)).await;
        assert!(r_orig.starts_with("HTTP/1.1 403"), "Cross-site Origin must be 403: {}", r_orig);

        // 3. Legitimate local non-browser MCP client (no Origin) -> 200 OK, NO wildcard `*` CORS, and strict CSP/security headers!
        let r_ok = send_raw_http(addr, &format!("GET /mcp HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n\r\n", addr)).await;
        assert!(r_ok.starts_with("HTTP/1.1 200"), "Local GET /mcp must succeed: {}", r_ok);
        let r_ok_lc = r_ok.to_lowercase();
        assert!(!r_ok_lc.contains("access-control-allow-origin: *"), "Must NEVER return wildcard CORS *: {}", r_ok);
        assert!(r_ok_lc.contains("content-security-policy:"), "Must emit CSP header: {}", r_ok);
        assert!(r_ok_lc.contains("x-content-type-options: nosniff"), "Must emit nosniff header: {}", r_ok);
        assert!(r_ok_lc.contains("x-frame-options: deny"), "Must emit X-Frame-Options: DENY: {}", r_ok);
        assert!(r_ok_lc.contains("referrer-policy: no-referrer"), "Must emit Referrer-Policy: no-referrer: {}", r_ok);

        // 4. Local browser Origin preflight -> 204 No Content reflecting exact localhost origin
        let r_opt = send_raw_http(addr, &format!("OPTIONS /mcp HTTP/1.1\r\nHost: {}\r\nOrigin: http://localhost:7860\r\nConnection: close\r\n\r\n", addr)).await;
        assert!(r_opt.starts_with("HTTP/1.1 204"), "Local OPTIONS must succeed: {}", r_opt);
        assert!(r_opt.to_lowercase().contains("access-control-allow-origin: http://localhost:7860"), "Must reflect exact local origin: {}", r_opt);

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
        assert!(r_unauth.starts_with("HTTP/1.1 401"), "Remote without token must be 401: {}", r_unauth);

        // 2. Remote Host + Origin WITH Bearer token -> 200 OK + reflected Origin
        let r_auth = send_raw_http(addr, "GET /mcp HTTP/1.1\r\nHost: lan-box.internal:7860\r\nOrigin: https://studio.internal\r\nAuthorization: Bearer s3cr3t-tok\r\nConnection: close\r\n\r\n").await;
        assert!(r_auth.starts_with("HTTP/1.1 200"), "Remote with valid Bearer token must succeed: {}", r_auth);
        assert!(r_auth.to_lowercase().contains("access-control-allow-origin: https://studio.internal"), "Must reflect allowed remote origin: {}", r_auth);

        // 3. Static `/` with `?token=` immediately redirects (303 See Other -> `/`) with HttpOnly cookie & no-store
        //    so `?token=` never persists in the URL bar, browser history, or Referer header!
        let r_ui = send_raw_http(addr, "GET /?token=s3cr3t-tok HTTP/1.1\r\nHost: lan-box.internal:7860\r\nConnection: close\r\n\r\n").await;
        let r_ui_lc = r_ui.to_lowercase();
        assert!(r_ui.starts_with("HTTP/1.1 303"), "Static /?token= must 303-redirect to strip token from URL: {}", r_ui);
        assert!(r_ui_lc.contains("location: /"), "Must redirect to clean /: {}", r_ui);
        assert!(r_ui_lc.contains("set-cookie: ouranix_token=s3cr3t-tok"), "Must set auth cookie: {}", r_ui);
        assert!(r_ui_lc.contains("cache-control: no-store"), "Must disable caching on token redirect: {}", r_ui);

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
        assert!(r_sess.starts_with("HTTP/1.1 200"), "POST /api/auth/session with valid token must succeed: {}", r_sess);
        assert!(r_sess.to_lowercase().contains("set-cookie: ouranix_token=s3cr3t-tok"), "Session login must set HttpOnly cookie: {}", r_sess);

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
        assert!(r_evil.starts_with("HTTP/1.1 403"), "Unauthenticated --allow-remote MUST block third-party cross-origin: {}", r_evil);
        assert!(!r_evil.to_lowercase().contains("access-control-allow-origin: https://evil.example"), "Must NOT reflect evil origin: {}", r_evil);

        let r_same = send_raw_http(addr2, "GET /mcp HTTP/1.1\r\nHost: 192.168.1.10:7860\r\nOrigin: http://192.168.1.10:7860\r\nConnection: close\r\n\r\n").await;
        assert!(r_same.starts_with("HTTP/1.1 200"), "Same-origin LAN UI must still work: {}", r_same);

        srv2.abort();
        let _ = fs::remove_dir_all(&tmp2);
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
        let res = crate::mcp::execute_tool(st.clone(), "ouranos_world_info", &json!({}), None).await;
        assert!(res.is_ok(), "Legacy ouranos_* tool alias must succeed: {:?}", res);

        // 2. Legacy header `X-Ouranos-Token` and cookie `ouranos_token` authenticate cleanly
        let mut h_hdr = HeaderMap::new();
        h_hdr.insert("x-ouranos-token", HeaderValue::from_static("compat-tok"));
        assert!(request_has_valid_token(&h_hdr, None, "compat-tok"));
        let mut h_ck = HeaderMap::new();
        h_ck.insert(header::COOKIE, HeaderValue::from_static("ouranos_token=compat-tok"));
        assert!(request_has_valid_token(&h_ck, None, "compat-tok"));

        // 3. Legacy `.ouranos` world snapshot loads seamlessly after saving and renaming to `.ouranos`
        let wf = st.workflows.get_or_create(Some("legacy_proj"), Some("LegacyCastle"));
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
        let wf_mgr2 = WorkflowManager::init(st.assets_dir.clone(), tmp.join("projects"), st.mods.clone());
        let loaded = wf_mgr2.get_or_create(Some("legacy_proj"), None);
        assert_ne!(loaded.world.read().get_id(3, 65, 3), 0, "Legacy .ouranos file must load cleanly!");

        let _ = fs::remove_dir_all(&tmp);
    }
}
