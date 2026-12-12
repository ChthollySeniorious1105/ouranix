//! Run a single copied executable with no external web or metadata files.
#![cfg(feature = "embed-web")]
use std::collections::HashSet;
use std::fs;
use std::io::{ErrorKind, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

static WORKSPACE_SEQ: AtomicU64 = AtomicU64::new(0);

/// Serializes binary staging (`fs::copy`) against `Command::spawn()` so Linux sibling threads
/// cannot inherit a writable FD across `fork()` and trigger `ETXTBSY` (`ExecutableFileBusy`).
fn stage_spawn_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

/// Allocates a unique loopback port never reused by sibling parallel tests in this process.
fn alloc_test_port() -> u16 {
    static USED: OnceLock<Mutex<HashSet<u16>>> = OnceLock::new();
    let mut guard = USED
        .get_or_init(|| Mutex::new(HashSet::new()))
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    loop {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind ephemeral loopback port");
        let port = listener.local_addr().unwrap().port();
        if guard.insert(port) {
            return port;
        }
    }
}

fn spawn_with_retry(command: &mut Command) -> Child {
    let mut last_err = None;
    for _ in 0..20 {
        let result = {
            let _guard = stage_spawn_lock().lock().unwrap_or_else(|e| e.into_inner());
            command.spawn()
        };
        match result {
            Ok(child) => return child,
            Err(e) if e.kind() == ErrorKind::ExecutableFileBusy || e.raw_os_error() == Some(26) => {
                last_err = Some(e);
                std::thread::sleep(Duration::from_millis(30));
            }
            Err(e) => panic!("failed to spawn portable binary: {e}"),
        }
    }
    panic!("failed to spawn portable binary after ETXTBSY retries: {last_err:?}");
}

fn output_with_retry(command: &mut Command) -> Output {
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    let child = spawn_with_retry(command);
    child.wait_with_output().expect("wait for portable binary")
}

struct Workspace(PathBuf);
impl Workspace {
    fn new() -> Self {
        let seq = WORKSPACE_SEQ.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "ouranix_portable_{}_{}_{}",
            std::process::id(),
            seq,
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}
impl Drop for Workspace {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct Server(Child, u16);
impl Drop for Server {
    fn drop(&mut self) {
        #[cfg(windows)]
        if self.0.try_wait().ok().flatten().is_none() {
            // A BAT launcher owns a cmd.exe -> ouranix.exe child tree.
            let _ = Command::new("taskkill")
                .args(["/PID", &self.0.id().to_string(), "/T", "/F"])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
impl Server {
    fn start(bin: &Path, cwd: &Path, args: &[&str], env_root: Option<&Path>) -> Self {
        let port = alloc_test_port();
        let mut command = Command::new(bin);
        command
            .args([
                "serve",
                "--port",
                &port.to_string(),
                "--tcp-port",
                "0",
                "--no-gpu",
            ])
            .args(args)
            .current_dir(cwd)
            .env("OURANIX_NO_AUTO_MC_JAR", "1")
            .env_remove("OURANIX_WEB_DIR")
            .env_remove("OURANIX_DATA_DIR")
            .env_remove("OURANIX_AUTH_TOKEN")
            .env_remove("OURANOS_AUTH_TOKEN")
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        if let Some(root) = env_root {
            command.env("OURANIX_DATA_DIR", root);
        }
        let child = spawn_with_retry(&mut command);
        let mut server = Self(child, port);
        let deadline = Instant::now() + Duration::from_secs(60);
        while Instant::now() < deadline {
            assert!(
                server.0.try_wait().unwrap().is_none(),
                "server exited during startup"
            );
            if let Ok(mut probe) = TcpStream::connect(("127.0.0.1", port)) {
                let _ = probe.set_read_timeout(Some(Duration::from_millis(500)));
                let req = format!(
                    "GET /api/status HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"
                );
                if probe.write_all(req.as_bytes()).is_ok() {
                    let mut buf = [0u8; 64];
                    if let Ok(n) = probe.read(&mut buf)
                        && n > 0
                        && std::str::from_utf8(&buf[..n])
                            .unwrap_or("")
                            .starts_with("HTTP/1.1")
                    {
                        return server;
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        panic!("portable server did not start");
    }

    fn get(&self, path: &str) -> String {
        let mut raw = String::new();
        for attempt in 0..4 {
            let mut stream = TcpStream::connect(("127.0.0.1", self.1)).unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(15)))
                .unwrap();
            write!(
                stream,
                "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nConnection: close\r\n\r\n",
                self.1
            )
            .unwrap();
            let _ = stream.flush();
            let mut bytes = Vec::new();
            match stream.read_to_end(&mut bytes) {
                Ok(_) => {}
                Err(e) if e.kind() == ErrorKind::ConnectionReset && !bytes.is_empty() => {}
                Err(e) if e.kind() == ErrorKind::ConnectionReset && attempt < 3 => {
                    std::thread::sleep(Duration::from_millis(50));
                    continue;
                }
                Err(e) => panic!("HTTP GET {path} failed: {e}"),
            }
            raw = String::from_utf8_lossy(&bytes).into_owned();
            if !raw.is_empty() || attempt == 3 {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let Some((headers, body)) = raw.split_once("\r\n\r\n") else {
            return raw;
        };
        if !headers
            .to_ascii_lowercase()
            .contains("transfer-encoding: chunked")
        {
            return raw;
        }
        let mut decoded = String::new();
        let mut rest = body;
        while let Some((size_line, after_size)) = rest.split_once("\r\n") {
            let size_hex = size_line.split(';').next().unwrap_or("").trim();
            let Ok(size) = usize::from_str_radix(size_hex, 16) else {
                break;
            };
            if size == 0 || after_size.len() < size {
                break;
            }
            decoded.push_str(&after_size[..size]);
            rest = after_size[size..]
                .strip_prefix("\r\n")
                .unwrap_or(&after_size[size..]);
        }
        format!("{headers}\r\n\r\n{decoded}")
    }
}

fn stage_binary(root: &Path) -> PathBuf {
    let dir = root.join("portable app");
    fs::create_dir_all(&dir).unwrap();
    let source = Path::new(env!("CARGO_BIN_EXE_ouranix"));
    let binary = dir.join(source.file_name().unwrap());
    let _guard = stage_spawn_lock().lock().unwrap_or_else(|e| e.into_inner());
    fs::copy(source, &binary).unwrap();
    binary
}

#[test]
fn standalone_binary_serves_embedded_web_from_an_unrelated_cwd() {
    let workspace = Workspace::new();
    let binary = stage_binary(&workspace.0);
    let cwd = workspace.0.join("unrelated cwd");
    fs::create_dir_all(&cwd).unwrap();
    let server = Server::start(&binary, &cwd, &[], None);
    for (url, mime) in [
        ("/", "text/html"),
        ("/manual", "text/html"),
        ("/studio.css", "text/css"),
        ("/js/studio.js", "application/javascript"),
        ("/js/ui_bindings.js", "application/javascript"),
        ("/js/manual.js", "application/javascript"),
        ("/js/client_jar_modal.js", "application/javascript"),
        ("/vendor/three.module.min.js", "application/javascript"),
        ("/vendor/OrbitControls.js", "application/javascript"),
        ("/assets/atlas_meta.json", "application/json"),
        ("/assets/atlas.png", "image/png"),
    ] {
        let response = server.get(url);
        assert!(
            response.starts_with("HTTP/1.1 200"),
            "{url}: {}",
            &response[..response.len().min(300)]
        );
        assert!(response.contains(mime), "wrong MIME for {url}");
        assert!(response.to_lowercase().contains("content-security-policy:"));
    }
    for url in [
        "/js/..%2FCargo.toml",
        "/vendor/..%5CCargo.toml",
        "/js/missing.js",
    ] {
        let response = server.get(url);
        assert!(
            response.starts_with("HTTP/1.1 400") || response.starts_with("HTTP/1.1 404"),
            "{url}"
        );
    }
    let portable = binary.parent().unwrap();
    assert!(portable.join("assets/atlas_meta.json").is_file());
    assert!(portable.join("projects").is_dir());
    assert!(!portable.join("web").exists());
    assert_eq!(
        fs::read_dir(&cwd).unwrap().count(),
        0,
        "launch directory must stay untouched"
    );
}

#[test]
fn explicit_data_root_overrides_environment_and_disk_web_updates_are_live() {
    let workspace = Workspace::new();
    let binary = stage_binary(&workspace.0);
    let cwd = workspace.0.join("caller");
    let web = workspace.0.join("custom web");
    fs::create_dir_all(&cwd).unwrap();
    fs::create_dir_all(web.join("js")).unwrap();
    fs::create_dir_all(web.join("vendor")).unwrap();
    fs::write(web.join("index.html"), "custom index").unwrap();
    fs::write(web.join("js/studio.js"), "custom module v1").unwrap();
    fs::write(web.join("vendor/OrbitControls.js"), "custom vendor").unwrap();
    let env_root = workspace.0.join("environment data");
    {
        let server = Server::start(&binary, &cwd, &[], Some(&env_root));
        assert!(server.get("/").contains("Ouranix Studio"));
        assert!(env_root.join("assets/atlas_meta.json").is_file());
    }
    let server = Server::start(
        &binary,
        &cwd,
        &[
            "--data-dir",
            "relative data",
            "--web-dir",
            web.to_str().unwrap(),
        ],
        Some(&env_root),
    );
    assert!(server.get("/").ends_with("custom index"));
    assert!(server.get("/js/studio.js").ends_with("custom module v1"));
    assert!(
        server
            .get("/vendor/OrbitControls.js")
            .ends_with("custom vendor")
    );
    fs::write(web.join("js/studio.js"), "custom module v2").unwrap();
    assert!(server.get("/js/studio.js").ends_with("custom module v2"));
    assert!(
        server.get("/manual").contains("js/manual.js"),
        "missing override falls back to embedded asset"
    );
    assert!(cwd.join("relative data/assets/atlas_meta.json").is_file());
    assert!(!binary.parent().unwrap().join("assets").exists());
}

fn direct_launch_command(binary: &Path, arguments: &[&str]) -> Command {
    let mut command = Command::new(binary);
    command.args(arguments);
    command
}

fn isolate_launcher<'a>(command: &'a mut Command, cwd: &Path) -> &'a mut Command {
    command
        .current_dir(cwd)
        .env("OURANIX_NO_BROWSER", "1")
        .env("OURANIX_NO_PAUSE", "1")
        .env("OURANIX_NO_AUTO_MC_JAR", "1")
        .env("OURANIX_PORT", "7860")
        .env("OURANIX_TCP_PORT", "7861")
        .env("OURANIX_PROFILE", "progressive")
        .env_remove("OURANIX_DATA_DIR")
        .env_remove("OURANIX_WEB_DIR")
        .env_remove("OURANIX_AUTH_TOKEN")
        .env_remove("OURANOS_AUTH_TOKEN")
}

#[test]
fn direct_launch_forwards_cli_overrides_without_duplicate_option_errors() {
    let workspace = Workspace::new();
    let binary = stage_binary(&workspace.0);
    let cwd = workspace.0.join("unrelated caller");
    fs::create_dir_all(&cwd).unwrap();
    let mut command = direct_launch_command(
        &binary,
        &[
            "--port",
            "18760",
            "--tcp-port",
            "0",
            "--profile",
            "full",
            "--data-dir",
            "relative data",
            "--web-dir",
            "missing-web",
            "--no-gpu",
        ],
    );
    let output = output_with_retry(isolate_launcher(&mut command, &cwd));
    let error = String::from_utf8_lossy(&output.stderr);
    // Invalid configuration must not announce URLs or launch a browser.
    assert_eq!(output.status.code(), Some(1), "direct: {error}");
    assert!(error.contains("Invalid --web-dir"), "direct: {error}");
    assert!(
        !error.contains("cannot be used multiple times"),
        "direct: {error}"
    );
    assert!(!String::from_utf8_lossy(&output.stdout).contains("Ouranix Studio:"));
    assert!(cwd.join("relative data/assets/atlas_meta.json").is_file());

    // Retired `--profile weak` must fail fast with exit code 2 and migration guidance.
    let mut retired_cmd = Command::new(&binary);
    retired_cmd
        .args([
            "--port",
            "0",
            "--tcp-port",
            "0",
            "--profile",
            "weak",
            "--no-gpu",
        ])
        .current_dir(&cwd)
        .env("OURANIX_NO_AUTO_MC_JAR", "1")
        .env("OURANIX_NO_PAUSE", "1");
    let retired = output_with_retry(&mut retired_cmd);
    let retired_err = String::from_utf8_lossy(&retired.stderr);
    assert_eq!(
        retired.status.code(),
        Some(2),
        "retired weak must exit 2: {retired_err}"
    );
    assert!(
        retired_err.contains("410 Gone") && retired_err.contains("ouranix_weak"),
        "expected migration guidance in stderr, got: {retired_err}"
    );
}

#[test]
fn direct_launch_announces_bound_ports_and_honors_env_and_cli_overrides() {
    let workspace = Workspace::new();
    let binary = stage_binary(&workspace.0);
    let cwd = workspace.0.join("unrelated caller");
    fs::create_dir_all(&cwd).unwrap();

    // 1. Bare zero-subcommand launch (same as double-clicking ouranix) honors OURANIX_* env defaults.
    {
        let port = alloc_test_port();
        let log_path = workspace.0.join("direct-env.log");
        let log = fs::File::create(&log_path).unwrap();
        let mut command = direct_launch_command(&binary, &["--data-dir", "env data", "--no-gpu"]);
        isolate_launcher(&mut command, &cwd)
            .env("OURANIX_PORT", port.to_string())
            .env("OURANIX_TCP_PORT", "0")
            .env("OURANIX_PROFILE", "progressive")
            .stdout(log.try_clone().unwrap())
            .stderr(log);
        let mut server = Server(spawn_with_retry(&mut command), port);
        let deadline = Instant::now() + Duration::from_secs(60);
        let studio = format!("Ouranix Studio: http://127.0.0.1:{port}/");
        loop {
            let output = fs::read_to_string(&log_path).unwrap();
            assert!(server.0.try_wait().unwrap().is_none(), "env: {output}");
            if output.contains(&studio) {
                assert!(output.contains(&format!("Manual: http://127.0.0.1:{port}/manual")));
                assert!(
                    output.contains(&format!("MCP (progressive): http://127.0.0.1:{port}/mcp"))
                );
                assert!(output.contains("Pure-TCP: DISABLED"));
                break;
            }
            assert!(Instant::now() < deadline, "env: {output}");
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(server.get("/").starts_with("HTTP/1.1 200"));
    }

    // 2. Explicit CLI flags override OURANIX_* env defaults in both split and `--flag=val` forms.
    for equals in [false, true] {
        let port = alloc_test_port();
        let port_text = port.to_string();
        let port_option = format!("--port={port}");
        let args = if equals {
            vec![
                "--port=1",
                port_option.as_str(),
                "--tcp-port=0",
                "--profile=full",
                "--no-browser",
            ]
        } else {
            vec![
                "--port",
                "1",
                "--port",
                port_text.as_str(),
                "--tcp-port",
                "0",
                "--profile",
                "full",
                "--no-browser",
            ]
        };
        let log_path = workspace.0.join(format!("direct-{equals}.log"));
        let log = fs::File::create(&log_path).unwrap();
        let mut command = direct_launch_command(&binary, &args);
        isolate_launcher(&mut command, &cwd)
            .args(["--data-dir", "relative data", "--no-gpu"])
            .stdout(log.try_clone().unwrap())
            .stderr(log);
        let mut server = Server(spawn_with_retry(&mut command), port);
        let deadline = Instant::now() + Duration::from_secs(60);
        let studio = format!("Ouranix Studio: http://127.0.0.1:{port}/");
        loop {
            let output = fs::read_to_string(&log_path).unwrap();
            assert!(server.0.try_wait().unwrap().is_none(), "direct: {output}");
            if output.contains(&studio) {
                assert!(output.contains(&format!("Manual: http://127.0.0.1:{port}/manual")));
                assert!(output.contains(&format!("MCP (full): http://127.0.0.1:{port}/mcp")));
                assert!(output.contains("Pure-TCP: DISABLED"));
                assert!(!output.contains("http://127.0.0.1:7860/"));
                break;
            }
            assert!(Instant::now() < deadline, "direct: {output}");
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(server.get("/").starts_with("HTTP/1.1 200"));
    }
}
