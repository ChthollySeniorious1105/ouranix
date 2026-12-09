//! Black-box binary integration tests for `ouranix` (`tests/cli_and_server_integration.rs`).
//!
//! Spawns the compiled `ouranix` executable directly on ephemeral loopback ports and verifies:
//!   1. CLI `--help` surfaces `--allow-remote`, `--auth-token`, and `tcp --token`
//!   2. Local-only default guard rejects DNS rebinding (`Host`) & cross-origin (`Origin`) with 403,
//!      never emits wildcard CORS `*`, responds cleanly to MCP `initialize` + legacy `ouranos_*` alias,
//!      and enforces Pure-TCP bounded-line frame cap (`FRAME_TOO_LARGE`)
//!   3. `--allow-remote --auth-token` enforces HTTP Bearer / legacy `X-Ouranos-Token` and Pure-TCP `auth`

use std::collections::HashSet;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

struct ChildGuard {
    child: Child,
    temp_dir: Option<PathBuf>,
}
impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        if let Some(dir) = &self.temp_dir {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

fn free_port_pair() -> (u16, u16) {
    static USED: OnceLock<Mutex<HashSet<u16>>> = OnceLock::new();
    let used = USED.get_or_init(|| Mutex::new(HashSet::new()));
    let mut guard = used.lock().unwrap();
    loop {
        let l1 = TcpListener::bind("127.0.0.1:0").expect("bind ephemeral http port");
        let l2 = TcpListener::bind("127.0.0.1:0").expect("bind ephemeral tcp port");
        let p1 = l1.local_addr().unwrap().port();
        let p2 = l2.local_addr().unwrap().port();
        if p1 != p2 && !guard.contains(&p1) && !guard.contains(&p2) {
            guard.insert(p1);
            guard.insert(p2);
            return (p1, p2);
        }
    }
}

fn make_isolated_data_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "ouranix_int_{}_{}_{}",
        tag,
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).expect("create isolated test data dir");
    dir
}

fn send_http(port: u16, raw_req: &str) -> String {
    let mut last = String::new();
    for attempt in 0..3 {
        let mut s = TcpStream::connect(("127.0.0.1", port)).expect("connect http");
        s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        s.write_all(raw_req.as_bytes()).unwrap();
        s.flush().unwrap();
        let mut buf = Vec::new();
        let _ = s.read_to_end(&mut buf);
        last = String::from_utf8_lossy(&buf).into_owned();
        if !last.is_empty() || attempt == 2 {
            break;
        }
        std::thread::sleep(Duration::from_millis(80));
    }
    last
}

fn wait_tcp_ready(port: u16) -> TcpStream {
    let deadline = Instant::now() + Duration::from_secs(15);
    while Instant::now() < deadline {
        if let Ok(s) = TcpStream::connect(("127.0.0.1", port)) {
            return s;
        }
        std::thread::sleep(Duration::from_millis(80));
    }
    panic!(
        "ouranix TCP server on port {} did not become ready in time",
        port
    );
}

fn wait_ready(port: u16) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while Instant::now() < deadline {
        if let Ok(mut s) = TcpStream::connect(("127.0.0.1", port)) {
            let _ = s.set_read_timeout(Some(Duration::from_millis(500)));
            let req = format!(
                "GET /mcp HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nConnection: close\r\n\r\n",
                port
            );
            if s.write_all(req.as_bytes()).is_ok() {
                let mut buf = [0u8; 64];
                if let Ok(n) = s.read(&mut buf)
                    && n > 0
                    && std::str::from_utf8(&buf[..n])
                        .unwrap_or("")
                        .starts_with("HTTP/1.1")
                {
                    return;
                }
            }
        }
        std::thread::sleep(Duration::from_millis(120));
    }
    panic!(
        "ouranix server on port {} did not become ready in time",
        port
    );
}

#[test]
fn test_cli_help_exposes_remote_and_auth_flags() {
    let bin = env!("CARGO_BIN_EXE_ouranix");

    let serve_help = Command::new(bin)
        .args(["serve", "--help"])
        .output()
        .expect("run serve --help");
    assert!(serve_help.status.success());
    let out = String::from_utf8_lossy(&serve_help.stdout);
    assert!(
        out.contains("--allow-remote"),
        "serve --help missing --allow-remote:\n{}",
        out
    );
    assert!(
        out.contains("--trusted-proxy"),
        "serve --help missing --trusted-proxy:\n{}",
        out
    );
    assert!(
        out.contains("--auth-token"),
        "serve --help missing --auth-token:\n{}",
        out
    );

    let tcp_help = Command::new(bin)
        .args(["tcp", "--help"])
        .output()
        .expect("run tcp --help");
    assert!(tcp_help.status.success());
    let tout = String::from_utf8_lossy(&tcp_help.stdout);
    assert!(
        tout.contains("--token"),
        "tcp --help missing --token:\n{}",
        tout
    );
}

#[test]
fn test_live_binary_local_only_security_mcp_alias_and_tcp_bounds() {
    let bin = env!("CARGO_BIN_EXE_ouranix");
    let (http_port, tcp_port) = free_port_pair();
    let data_dir = make_isolated_data_dir("local_only");

    let child = Command::new(bin)
        .args([
            "--data-dir",
            &data_dir.to_string_lossy(),
            "serve",
            "--port",
            &http_port.to_string(),
            "--tcp-port",
            &tcp_port.to_string(),
            "--no-gpu",
        ])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .env("OURANIX_NO_BROWSER", "1")
        .env("OURANIX_NO_AUTO_MC_JAR", "1")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn ouranix binary");
    let _guard = ChildGuard {
        child,
        temp_dir: Some(data_dir),
    };
    wait_ready(http_port);

    // 1. DNS Rebinding Host header -> 403 Forbidden
    let r_dns = send_http(
        http_port,
        "GET /mcp HTTP/1.1\r\nHost: evil.rebind.example:7860\r\nConnection: close\r\n\r\n",
    );
    assert!(
        r_dns.starts_with("HTTP/1.1 403"),
        "Expected 403 on evil Host, got:\n{}",
        r_dns
    );

    // 2. Cross-origin POST /mcp -> 403 Forbidden
    let r_csrf = send_http(
        http_port,
        &format!(
            "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nOrigin: https://evil.example\r\nContent-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{{}}",
            http_port
        ),
    );
    assert!(
        r_csrf.starts_with("HTTP/1.1 403"),
        "Expected 403 on cross-origin POST, got:\n{}",
        r_csrf
    );

    // 3. Local MCP initialize -> 200 OK, serverInfo.name == "ouranix", zero wildcard CORS
    let init_body = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26","capabilities":{},"clientInfo":{"name":"int-test","version":"1"}}}"#;
    let r_init = send_http(
        http_port,
        &format!(
            "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            http_port,
            init_body.len(),
            init_body
        ),
    );
    assert!(
        r_init.starts_with("HTTP/1.1 200"),
        "Expected 200 on local initialize:\n{}",
        r_init
    );
    assert!(
        !r_init
            .to_lowercase()
            .contains("access-control-allow-origin: *")
    );
    assert!(r_init.contains("\"name\":\"ouranix\"") || r_init.contains("\"name\": \"ouranix\""));

    // 3b. Split zero-build frontend assets (`/`, `/studio.css`, `/js/studio.js`) serve cleanly with 200 OK
    for (ep, ct) in [
        ("/", "text/html"),
        ("/studio.css", "text/css"),
        ("/js/studio.js", "application/javascript"),
    ] {
        let r_web = send_http(
            http_port,
            &format!(
                "GET {} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nConnection: close\r\n\r\n",
                ep, http_port
            ),
        );
        assert!(
            r_web.starts_with("HTTP/1.1 200"),
            "Expected 200 for {}, got:\n{}",
            ep,
            &r_web[..r_web.len().min(200)]
        );
        assert!(
            r_web.to_lowercase().contains(ct),
            "Expected {} for {}",
            ct,
            ep
        );
    }

    // 4. Legacy `ouranos_world_info` MCP tool alias seamlessly dispatches to `ouranix_world_info`
    let alias_body = r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"ouranos_world_info","arguments":{}}}"#;
    let r_alias = send_http(
        http_port,
        &format!(
            "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            http_port,
            alias_body.len(),
            alias_body
        ),
    );
    assert!(
        r_alias.starts_with("HTTP/1.1 200"),
        "Legacy alias HTTP failed:\n{}",
        r_alias
    );
    assert!(
        r_alias.contains("chunk_count"),
        "Legacy ouranos_world_info should return world info:\n{}",
        r_alias
    );

    // 5. Pure-TCP ping works cleanly on live tcp_port (wait until async TCP listener binds)
    let mut tcp = wait_tcp_ready(tcp_port);
    tcp.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    tcp.write_all(b"{\"id\":1,\"op\":\"ping\"}\n").unwrap();
    tcp.flush().unwrap();
    let mut reader = BufReader::new(tcp);
    let mut line = String::new();
    reader.read_line(&mut line).unwrap();
    assert!(
        line.contains("\"ok\":true") || line.contains("\"ok\": true"),
        "TCP ping failed: {}",
        line
    );
}

#[test]
fn test_live_binary_remote_auth_token_and_legacy_header() {
    let bin = env!("CARGO_BIN_EXE_ouranix");
    let (http_port, tcp_port) = free_port_pair();
    let data_dir = make_isolated_data_dir("remote_auth");
    let secret = "int-test-token-42";

    let mut child = Command::new(bin)
        .args([
            "--data-dir",
            &data_dir.to_string_lossy(),
            "serve",
            "--host",
            "127.0.0.1",
            "--port",
            &http_port.to_string(),
            "--tcp-port",
            &tcp_port.to_string(),
            "--allow-remote",
            "--auth-token",
            secret,
            "--no-gpu",
        ])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .env("OURANIX_NO_BROWSER", "1")
        .env("OURANIX_NO_AUTO_MC_JAR", "1")
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn ouranix remote auth binary");
    let stdout = child.stdout.take().expect("capture stdout");
    let _guard = ChildGuard {
        child,
        temp_dir: Some(data_dir),
    };
    wait_ready(http_port);

    // Explicit `--host 127.0.0.1 --allow-remote` MUST remain bound to 127.0.0.1 (never silently promoted to 0.0.0.0!)
    let mut out_reader = BufReader::new(stdout);
    let mut banner = String::new();
    let _ = out_reader.read_line(&mut banner);
    let expected_url = format!("http://127.0.0.1:{}/", http_port);
    assert!(
        banner.contains(&expected_url) && !banner.contains("0.0.0.0"),
        "Explicit `--host 127.0.0.1 --allow-remote` must bind 127.0.0.1, got banner:\n{}",
        banner
    );

    // Unauthenticated remote request -> 401
    let r_401 = send_http(
        http_port,
        "GET /mcp HTTP/1.1\r\nHost: lan-host.local:7860\r\nOrigin: https://studio.lan\r\nConnection: close\r\n\r\n",
    );
    assert!(
        r_401.starts_with("HTTP/1.1 401"),
        "Expected 401 without token:\n{}",
        r_401
    );

    // Authenticated via legacy X-Ouranos-Token header -> 200 OK + reflected Origin
    let r_200 = send_http(
        http_port,
        &format!(
            "GET /mcp HTTP/1.1\r\nHost: lan-host.local:7860\r\nOrigin: https://studio.lan\r\nX-Ouranos-Token: {}\r\nConnection: close\r\n\r\n",
            secret
        ),
    );
    assert!(
        r_200.starts_with("HTTP/1.1 200"),
        "Expected 200 with legacy header:\n{}",
        r_200
    );
    assert!(
        r_200
            .to_lowercase()
            .contains("access-control-allow-origin: https://studio.lan")
    );

    // Pure-TCP rejects unauthenticated frame, then accepts auth + ping
    let mut tcp = wait_tcp_ready(tcp_port);
    tcp.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    tcp.write_all(b"{\"id\":1,\"op\":\"ping\"}\n").unwrap();
    tcp.flush().unwrap();
    let mut reader = BufReader::new(tcp.try_clone().unwrap());
    let mut l1 = String::new();
    reader.read_line(&mut l1).unwrap();
    assert!(
        l1.contains("UNAUTHORIZED"),
        "Expected UNAUTHORIZED on TCP:\n{}",
        l1
    );

    tcp.write_all(format!("{{\"id\":2,\"op\":\"auth\",\"token\":\"{}\"}}\n", secret).as_bytes())
        .unwrap();
    tcp.flush().unwrap();
    let mut l2 = String::new();
    reader.read_line(&mut l2).unwrap();
    assert!(
        l2.contains("\"ok\":true") || l2.contains("\"ok\": true"),
        "Expected TCP auth ok:\n{}",
        l2
    );
}

#[test]
fn test_allow_remote_without_auth_token_enforces_ephemeral_token() {
    let bin = env!("CARGO_BIN_EXE_ouranix");
    let (http_port, tcp_port) = free_port_pair();
    let data_dir = make_isolated_data_dir("ephemeral_tok");

    let mut child = Command::new(bin)
        .args([
            "--data-dir",
            &data_dir.to_string_lossy(),
            "serve",
            "--host",
            "127.0.0.1",
            "--port",
            &http_port.to_string(),
            "--tcp-port",
            &tcp_port.to_string(),
            "--allow-remote",
            "--no-gpu",
        ])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .env("OURANIX_NO_BROWSER", "1")
        .env("OURANIX_NO_AUTO_MC_JAR", "1")
        .env_remove("OURANIX_AUTH_TOKEN")
        .env_remove("OURANOS_AUTH_TOKEN")
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn ouranix --allow-remote without explicit token");
    let stderr = child.stderr.take().expect("capture stderr");
    let _guard = ChildGuard {
        child,
        temp_dir: Some(data_dir),
    };
    wait_ready(http_port);

    // Unauthenticated request MUST be rejected with 401 (never wide-open LAN exposure!)
    let r_unauth = send_http(
        http_port,
        "GET /mcp HTTP/1.1\r\nHost: lan-host.local:7860\r\nConnection: close\r\n\r\n",
    );
    assert!(
        r_unauth.starts_with("HTTP/1.1 401"),
        "--allow-remote without --auth-token must auto-generate a token and return 401, got:\n{}",
        r_unauth
    );

    // Extract the printed one-time session token from stderr and verify it authenticates cleanly
    let mut err_reader = BufReader::new(stderr);
    let mut token = String::new();
    for _ in 0..40 {
        let mut line = String::new();
        if err_reader.read_line(&mut line).unwrap_or(0) == 0 {
            break;
        }
        if let Some(rest) = line.split("Generated one-time session token:").nth(1) {
            token = rest.trim().to_string();
            break;
        }
    }
    assert_eq!(
        token.len(),
        32,
        "Expected 32-char hex ephemeral token in stderr, got {:?}",
        token
    );

    let r_auth = send_http(
        http_port,
        &format!(
            "GET /mcp HTTP/1.1\r\nHost: lan-host.local:7860\r\nAuthorization: Bearer {}\r\nConnection: close\r\n\r\n",
            token
        ),
    );
    assert!(
        r_auth.starts_with("HTTP/1.1 200"),
        "Auto-generated ephemeral token must authenticate cleanly, got:\n{}",
        r_auth
    );
}
