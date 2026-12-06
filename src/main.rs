use clap::{Parser, Subcommand};
use ouranix::projects::WorkflowManager;
use ouranix::server::{build_router, AppState};
use ouranix::{audit_log, base_atlas, gpu, library, mods, server, tcp_weak, weak_mode};
use parking_lot::RwLock;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

#[derive(Parser)]
#[command(
    name = "ouranix",
    version,
    about = concat!("Ouranix v", env!("CARGO_PKG_VERSION"), " (AGPL-3.0) — Native Rust + wgpu Minecraft Java (1.20.1/1.21.1/1.21.11/26.3 + Litematica v7) 3D Studio, 49-Tool MCP Server, Pure-TCP Engine, and Offline Renderer")
)]
struct Cli {
    #[command(subcommand)]
    cmd: Option<Commands>,
}

#[derive(Subcommand)]
enum Commands {
    /// Run live Ouranix multi-workflow Rust engine + Hardware GPU Offload + Ouranix Studio 3D viewport + MCP HTTP (/mcp)
    Serve {
        #[arg(long, default_value_t = 7860)]
        port: u16,
        /// Bind IP/host (defaults to `127.0.0.1` in local-only mode, or `0.0.0.0` when `--allow-remote` is set without `--host`; pass `--host 127.0.0.1 --allow-remote` to bind loopback-only behind a reverse proxy or SSH tunnel)
        #[arg(long)]
        host: Option<String>,
        /// Disable automatic hardware GPU compute offload and force pure CPU Rayon fallback
        #[arg(long, default_value_t = false)]
        no_gpu: bool,
        /// Default MCP tool profile: `full` (49 tools for flagship models) or `weak` (13-tool zero-sample guided 6-stage mode for DeepSeek-Flash / Qwen-Flash / weak models). Always overridable per-URL via ?profile=full|weak.
        #[arg(long, default_value = "full")]
        profile: String,
        /// Native Pure-TCP Weak-Mode NDJSON server port (0 disables). Zero MCP overhead; shares live Ouranix Studio 3D state.
        #[arg(long, default_value_t = 7861)]
        tcp_port: u16,
        /// Explicitly allow non-local (LAN/WAN) access: relaxes Host/Origin local-only guard and defaults `--host` to `0.0.0.0` if omitted (explicit `--host 127.0.0.1` stays loopback-only). Combine with `--auth-token` for protected remote access.
        #[arg(long, default_value_t = false)]
        allow_remote: bool,
        /// Trust the rightmost proxy-appended `X-Forwarded-For` IP (only from loopback/private proxy peers) for HTTP rate-limiting and audit attribution. Default false: always key strictly on socket peer IP.
        #[arg(long, default_value_t = false)]
        trusted_proxy: bool,
        /// Optional bearer/query/header secret token (`OURANIX_AUTH_TOKEN` env also supported) required on `/mcp`, `/sse`, `/api/*`, `/ws` and Pure-TCP `:7861`.
        #[arg(long)]
        auth_token: Option<String>,
        /// Optional path to a local official Minecraft client `.jar` (also supports `OURANIX_MC_JAR` env) for client-side vanilla texture extraction.
        #[arg(long)]
        mc_jar: Option<PathBuf>,
    },
    /// Send NDJSON commands directly to the Pure-TCP Weak-Mode engine (default 127.0.0.1:7861) with zero MCP overhead
    Tcp {
        #[arg(long, default_value = "127.0.0.1")]
        host: String,
        #[arg(long, default_value_t = 7861)]
        port: u16,
        /// Optional default world/workflow ID injected into requests missing `world`
        #[arg(long)]
        world: Option<String>,
        /// Optional auth token (or env `OURANIX_AUTH_TOKEN`) when connecting to a `--auth-token` protected server
        #[arg(long)]
        token: Option<String>,
        /// Optional path to an NDJSON file to execute over one persistent TCP session
        #[arg(long)]
        file: Option<PathBuf>,
        /// Optional single JSON command (if omitted and --file omitted, reads NDJSON lines from stdin)
        cmd: Option<String>,
    },
    /// Run MCP Stdio transport bridge (supports newline-JSON & Content-Length framing for any Stdio MCP harness)
    McpStdio {
        #[arg(long, default_value = "127.0.0.1")]
        host: String,
        #[arg(long, default_value_t = 7860)]
        port: u16,
        /// Optional dedicated workflow/world ID so multiple agents build in parallel!
        #[arg(long)]
        world: Option<String>,
        /// Optional MCP profile override (`full` | `weak`)
        #[arg(long)]
        profile: Option<String>,
    },
    /// Print ready-to-use MCP configuration snippets (all | claude | codex | cursor | windsurf | gemini | opencode | vscode | cline | claude-desktop | cherry | zed | trae | continue | antigravity | http | sse | stdio)
    Setup {
        #[arg(default_value = "all")]
        client: String,
        #[arg(long, default_value_t = 7860)]
        port: u16,
        #[arg(long)]
        world: Option<String>,
    },
}

/// Resolve runtime root directory cleanly:
/// ALWAYS prefer `exe.parent()` first so portable release bundles stay 100% self-contained!
fn resolve_root_dir() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(p0) = exe.parent()
            && p0.join("assets").is_dir() {
                return p0.to_path_buf();
            }
        if let Some(p2) = exe.parent().and_then(|p| p.parent()).and_then(|p| p.parent())
            && p2.join("assets").is_dir() {
                return p2.to_path_buf();
            }
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

fn print_setup(client: &str, port: u16, world: Option<&str>) {
    let default_exe = if cfg!(windows) { "ouranix.exe" } else { "./ouranix" };
    let exe_s = std::env::current_exe()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|_| default_exe.to_string());
    let exe_esc = exe_s.replace('\\', "\\\\");
    let qs = world.map(|w| format!("?world={}", w)).unwrap_or_default();
    let http_url = format!("http://127.0.0.1:{}/mcp{}", port, qs);
    let sse_url = format!("http://127.0.0.1:{}/sse{}", port, qs);
    let w_arg = world
        .map(|w| format!(", \"--world\", \"{}\"", w))
        .unwrap_or_default();
    let c = client.trim().to_lowercase();
    let show_all = c.is_empty() || c == "all";
    let mut matched = false;

    if show_all || c == "http" || c == "sse" || c == "stdio" {
        matched = true;
        println!("\n=== 通用 MCP 接入端点（支持任意兼容 MCP 协议的 CLI / IDE / Agent Harness） ===");
        println!("  Streamable HTTP (2025-03-26 / 2025-06-18 / 2025-11-25): {}", http_url);
        println!("  Legacy SSE      (2024-11-05):                           {}", sse_url);
        println!(
            "  Stdio Bridge    (任意 Stdio 客户端):                     {} mcp-stdio --port {}{}",
            exe_s,
            port,
            world.map(|w| format!(" --world {}", w)).unwrap_or_default()
        );
        println!(
            "  Pure-TCP Weak   (弱模型零MCP纯TCP直连 / Python SDK):      tcp://127.0.0.1:7861 (NDJSON | {} tcp | python ouranix_tcp.py)",
            exe_s
        );
    }
    if show_all || c == "claude" || c == "claudecode" || c == "claude-code" {
        matched = true;
        println!("\n=== Claude Code (CLI / .mcp.json) ===");
        println!("HTTP 一键挂载: claude mcp add --transport http ouranix {}", http_url);
        println!(
            "或项目 .mcp.json (Stdio):\n{{\n  \"mcpServers\": {{\n    \"ouranix\": {{\n      \"command\": \"{}\",\n      \"args\": [\"mcp-stdio\", \"--port\", \"{}\"{}]\n    }}\n  }}\n}}",
            exe_esc, port, w_arg
        );
    }
    if show_all || c == "codex" || c == "openai-codex" {
        matched = true;
        println!("\n=== OpenAI Codex CLI (~/.codex/config.toml) ===");
        println!("[mcp_servers.ouranix]\nurl = \"{}\"", http_url);
        println!(
            "\n# 或 Stdio 方式:\n[mcp_servers.ouranix]\ncommand = \"{}\"\nargs = [\"mcp-stdio\", \"--port\", \"{}\"{}]",
            exe_esc, port, w_arg
        );
    }
    if show_all || c == "cursor" || c == "windsurf" || c == "trae" {
        matched = true;
        println!("\n=== Cursor (~/.cursor/mcp.json) / Windsurf / Trae ===");
        println!(
            "{{\n  \"mcpServers\": {{\n    \"ouranix\": {{\n      \"url\": \"{}\"\n    }}\n  }}\n}}",
            http_url
        );
        println!("# 若旧版本仅支持 SSE，将 url 改为: {}", sse_url);
    }
    if show_all || c == "gemini" || c == "gemini-cli" {
        matched = true;
        println!("\n=== Gemini CLI (~/.gemini/settings.json) ===");
        println!(
            "{{\n  \"mcpServers\": {{\n    \"ouranix\": {{\n      \"httpUrl\": \"{}\"\n    }}\n  }}\n}}",
            http_url
        );
    }
    if show_all || c == "opencode" {
        matched = true;
        println!("\n=== OpenCode (opencode.json) ===");
        println!(
            "{{\n  \"mcp\": {{\n    \"ouranix\": {{\n      \"type\": \"remote\",\n      \"url\": \"{}\"\n    }}\n  }}\n}}",
            http_url
        );
    }
    if show_all || c == "vscode" || c == "copilot" {
        matched = true;
        println!("\n=== VS Code / GitHub Copilot (.vscode/mcp.json) ===");
        println!(
            "{{\n  \"servers\": {{\n    \"ouranix\": {{\n      \"type\": \"http\",\n      \"url\": \"{}\"\n    }}\n  }}\n}}",
            http_url
        );
    }
    if show_all || c == "cline" || c == "roo" || c == "roo-code" || c == "kilo" || c == "kilo-code" {
        matched = true;
        println!("\n=== Cline / Roo Code / Kilo Code ===");
        println!(
            "{{\n  \"mcpServers\": {{\n    \"ouranix\": {{\n      \"type\": \"streamableHttp\",\n      \"url\": \"{}\"\n    }}\n  }}\n}}",
            http_url
        );
        println!("# 若选择 SSE 类型，使用 url: {}", sse_url);
    }
    if show_all || c == "claude-desktop" || c == "desktop" || c == "zed" || c == "continue" {
        matched = true;
        println!("\n=== Claude Desktop / Zed / Continue (Stdio Bridge) ===");
        println!(
            "{{\n  \"mcpServers\": {{\n    \"ouranix\": {{\n      \"command\": \"{}\",\n      \"args\": [\"mcp-stdio\", \"--port\", \"{}\"{}]\n    }}\n  }}\n}}",
            exe_esc, port, w_arg
        );
    }
    if show_all || c == "cherry" || c == "cherry-studio" {
        matched = true;
        println!("\n=== Cherry Studio ===");
        println!("类型选择 Streamable HTTP，URL 填写: {}", http_url);
        println!("或类型选择 SSE，URL 填写:          {}", sse_url);
    }
    if show_all || c == "antigravity" || c == "agy" {
        matched = true;
        println!("\n=== Antigravity (~/.gemini/config/mcp_config.json) ===");
        println!(
            "{{\n  \"mcpServers\": {{\n    \"ouranix\": {{\n      \"url\": \"{}\"\n    }}\n  }}\n}}",
            http_url
        );
    }
    if !matched {
        println!(
            "未识别的客户端名称 `{}`。可选: all | claude | codex | cursor | windsurf | gemini | opencode | vscode | cline | claude-desktop | cherry | zed | trae | continue | antigravity | http | sse | stdio",
            client
        );
    }
}

/// Resolve the bind host: an explicitly provided `--host` is ALWAYS respected (including
/// `--host 127.0.0.1 --allow-remote` for reverse-proxy / SSH-tunnel deployments). When `--host`
/// is omitted, binds `0.0.0.0` if `--allow-remote` is set, otherwise `127.0.0.1`.
fn resolve_bind_host(host: Option<String>, allow_remote: bool) -> String {
    match host.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
        Some(explicit) => explicit,
        None if allow_remote => "0.0.0.0".to_string(),
        None => "127.0.0.1".to_string(),
    }
}

#[tokio::main]
async fn main() {
    let cli = Cli::parse();
    let root = resolve_root_dir();

    match cli.cmd.unwrap_or(Commands::Serve {
        port: 7860,
        host: None,
        no_gpu: false,
        profile: "full".to_string(),
        tcp_port: 7861,
        allow_remote: false,
        trusted_proxy: false,
        auth_token: None,
        mc_jar: None,
    }) {
        Commands::Serve {
            port,
            host,
            no_gpu,
            profile,
            tcp_port,
            allow_remote,
            trusted_proxy,
            auth_token,
            mc_jar,
        } => {
            base_atlas::set_mc_jar_override(mc_jar);
            let effective_host = resolve_bind_host(host, allow_remote);
            let resolved_token = auth_token
                .or_else(|| std::env::var("OURANIX_AUTH_TOKEN").ok())
                .or_else(|| std::env::var("OURANOS_AUTH_TOKEN").ok())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            let def_prof = weak_mode::McpProfile::parse(Some(&profile)).unwrap_or(weak_mode::McpProfile::Full);
            weak_mode::set_default_profile(def_prof);
            let assets_dir = root.join("assets");
            let exports_dir = root.join("exports");
            let projects_dir = root.join("projects");
            let mods_dir = root.join("mods");
            let library_dir = root.join("library");
            let client_jars_dir = root.join("client_jars");
            let web_dir = root.join("web");
            std::fs::create_dir_all(&exports_dir).ok();
            std::fs::create_dir_all(&projects_dir).ok();
            std::fs::create_dir_all(&mods_dir).ok();
            std::fs::create_dir_all(&library_dir).ok();
            std::fs::create_dir_all(&client_jars_dir).ok();

            let mod_reg = mods::ModRegistry::init(assets_dir.clone(), mods_dir);
            let boot_atlas_source = mod_reg.atlas_source.clone();
            let boot_atlas_fallback = mod_reg.atlas_is_fallback && mod_reg.active_resource_pack.is_none();
            let boot_client_jars_dir = mod_reg.client_jars_dir.clone();
            let gpu_st = gpu::init_gpu(&assets_dir, !no_gpu);
            let boot_mod_count = mod_reg.mods.len();
            let boot_mod_blocks = mod_reg.blocks.len();
            let boot_custom_heads = mod_reg.custom_heads.len();
            if boot_mod_count > 0 || boot_custom_heads > 0 || mod_reg.active_resource_pack.is_some() {
                gpu::reload_gpu_atlas(&mod_reg.atlas_rgba, mod_reg.grid_cols, mod_reg.tile_px, mod_reg.atlas_px);
            }
            let lib_mgr = library::AssetLibrary::init(library_dir, assets_dir.clone(), Some(&mod_reg));
            let boot_lib_count = lib_mgr.index.len();
            let mods = Arc::new(RwLock::new(mod_reg));
            let library = Arc::new(RwLock::new(lib_mgr));
            let workflows = WorkflowManager::init(assets_dir.clone(), projects_dir, mods.clone());
            let config_path = root.join("ouranix_config.json");
            let legacy_config_path = root.join("ouranos_config.json");
            let loaded_cfg = if config_path.is_file() {
                server::OuranixUserConfig::load(&config_path)
            } else if legacy_config_path.is_file() {
                server::OuranixUserConfig::load(&legacy_config_path)
            } else {
                server::OuranixUserConfig::default()
            };
            let initial_perturb = loaded_cfg.prompt_perturbation.clone();
            let audit_log_path = root.join("audit.jsonl");
            let audit_logger = Arc::new(audit_log::AuditLogger::new(audit_log_path.clone()));
            if let Err(e) = audit_logger.check_writable() {
                eprintln!("==========================================================================");
                eprintln!("[AUDIT WARNING] Structured audit log is NOT writable at startup!");
                eprintln!("  {}", e);
                eprintln!("  Tool calls and HTTP mutations will still execute, but audit records");
                eprintln!("  will fail and increment `audit.write_failures` in GET /api/info.");
                eprintln!("==========================================================================");
            }
            let state = Arc::new(AppState {
                workflows,
                mods,
                library,
                prompt_perturb: Arc::new(RwLock::new(initial_perturb)),
                user_config: Arc::new(RwLock::new(loaded_cfg)),
                config_path,
                sse_sessions: Arc::new(RwLock::new(std::collections::HashMap::new())),
                studio_jobs: Arc::new(RwLock::new(std::collections::HashMap::new())),
                assets_dir,
                exports_dir,
                web_dir,
                port,
                tcp_port,
                allow_remote,
                trusted_proxy,
                auth_token: resolved_token.clone(),
                audit_log: audit_logger,
                http_inflight_sem: Arc::new(tokio::sync::Semaphore::new(server::DEFAULT_HTTP_MAX_CONCURRENT)),
                http_rate_limiter: Arc::new(parking_lot::Mutex::new(server::HttpRateLimiter::for_mode(allow_remote))),
            });

            // Background Pure-TCP Weak-Mode NDJSON server (shares live AppState & WebSocket 3D viewport)
            if tcp_port > 0 {
                let state_tcp = state.clone();
                let host_tcp = effective_host.clone();
                tokio::spawn(async move {
                    if let Err(e) = tcp_weak::serve_tcp_weak(state_tcp, host_tcp, tcp_port).await {
                        eprintln!("[Ouranix TCP] warning: {}", e);
                    }
                });
            }

            // Background idle crash-recovery autosave (runs every 30s; snapshots modified worlds idle >= 15s)
            let state_auto = state.clone();
            tokio::spawn(async move {
                let mut tick = tokio::time::interval(std::time::Duration::from_secs(30));
                tick.tick().await;
                loop {
                    tick.tick().await;
                    let st = state_auto.clone();
                    let _ = tokio::task::spawn_blocking(move || st.workflows.run_idle_autosave_pass(15)).await;
                }
            });

            let app = build_router(state);
            let addr = format!("{}:{}", effective_host, port);
            let listener = tokio::net::TcpListener::bind(&addr)
                .await
                .unwrap_or_else(|e| panic!("Failed to bind {}: {}", addr, e));
            let gpu_label = if gpu_st.enabled {
                format!("ENABLED ({} via {} · {})", gpu_st.adapter_name, gpu_st.backend, gpu_st.device_type)
            } else {
                "CPU Rayon Fallback".to_string()
            };
            let tcp_label = if tcp_port > 0 {
                format!("tcp://{}:{}", effective_host, tcp_port)
            } else {
                "DISABLED".to_string()
            };
            let access_label = match (allow_remote, resolved_token.is_some()) {
                (false, false) => "Local-Only (strict Host/Origin guard)".to_string(),
                (false, true) => "Local-Only + Auth-Token".to_string(),
                (true, false) => "REMOTE ENABLED (--allow-remote, NO AUTH TOKEN — cross-origin blocked)".to_string(),
                (true, true) => "REMOTE ENABLED (--allow-remote + Auth-Token)".to_string(),
            };
            if allow_remote && resolved_token.is_none() {
                eprintln!("==========================================================================");
                eprintln!("[SECURITY WARNING] --allow-remote is enabled WITHOUT --auth-token!");
                eprintln!("  The server is listening on {} without authentication.", addr);
                eprintln!("  Cross-origin browser requests remain blocked to prevent CSRF,");
                eprintln!("  but any host on your network can call /mcp, /api/*, and TCP :7861.");
                eprintln!("  STRONGLY RECOMMENDED: pass --auth-token <SECRET> or set OURANIX_AUTH_TOKEN.");
                eprintln!("==========================================================================");
            }
            if boot_atlas_fallback {
                eprintln!("==========================================================================");
                eprintln!("[Ouranix 贴图提示] 当前正使用内置程序化兼容贴图（未检测到本地 Minecraft 客户端 .jar）。");
                eprintln!("  如需加载原版高清方块贴图，请任选其一：");
                eprintln!("  1. 将你的客户端 .jar（如 1.21.11.jar）放入目录: {}", boot_client_jars_dir.display());
                eprintln!("  2. 或在浏览器打开 Ouranix Studio (http://{}/) 直接通过弹窗导入 .jar；", addr);
                eprintln!("  3. 或启动时指定 CLI 参数: ouranix serve --mc-jar \"<客户端.jar路径>\"");
                eprintln!("==========================================================================");
            }
            println!(
                "Ouranix v{} (AGPL-3.0) running at http://{}/ (Access: {} | Textures: {} | MCP HTTP: http://{}/mcp | Weak HTTP: http://{}/mcp?profile=weak | Pure-TCP Weak: {} | MCP SSE: http://{}/sse | Default Profile: {} | MC: 1.20.1/1.21.1/1.21.11/26.3 | GPU: {} | Mods: {} ({} blocks) | Library: {} assets)",
                env!("CARGO_PKG_VERSION"),
                addr,
                access_label,
                boot_atlas_source,
                addr,
                addr,
                tcp_label,
                addr,
                def_prof.as_str(),
                gpu_label,
                boot_mod_count,
                boot_mod_blocks,
                boot_lib_count
            );
            let _ = std::io::Write::flush(&mut std::io::stdout());
            if let Err(e) = axum::serve(
                listener,
                app.into_make_service_with_connect_info::<std::net::SocketAddr>(),
            )
            .await
            {
                eprintln!("[Ouranix] HTTP server error: {}", e);
                std::process::exit(1);
            }
        }
        Commands::Tcp { host, port, world, token, file, cmd } => {
            let tok = token
                .or_else(|| std::env::var("OURANIX_AUTH_TOKEN").ok())
                .or_else(|| std::env::var("OURANOS_AUTH_TOKEN").ok())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            if let Err(e) = run_tcp_cli(&host, port, world.as_deref(), tok.as_deref(), file.as_deref(), cmd.as_deref()).await {
                eprintln!("[Ouranix TCP CLI] {}", e);
                std::process::exit(1);
            }
        }
        Commands::McpStdio { host, port, world, profile } => {
            use tokio::io::AsyncReadExt;
            let mut reader = BufReader::new(tokio::io::stdin());
            let mut stdout = tokio::io::stdout();
            let mut qparts: Vec<String> = Vec::new();
            if let Some(ref w) = world
                && !w.trim().is_empty() {
                    qparts.push(format!("world={}", w.trim()));
                }
            if let Some(ref p) = profile
                && !p.trim().is_empty() {
                    qparts.push(format!("profile={}", p.trim()));
                }
            let path = if qparts.is_empty() {
                "/mcp".to_string()
            } else {
                format!("/mcp?{}", qparts.join("&"))
            };
            let mut line_buf = String::new();
            loop {
                line_buf.clear();
                let n = match reader.read_line(&mut line_buf).await {
                    Ok(0) => break,
                    Ok(n) => n,
                    Err(_) => break,
                };
                if n == 0 {
                    break;
                }
                let trimmed = line_buf.trim();
                if trimmed.is_empty() {
                    continue;
                }

                // Auto-detect LSP Content-Length framing vs MCP newline-delimited JSON-RPC!
                let (payload, use_content_length) = if let Some(cl_str) = trimmed
                    .strip_prefix("Content-Length:")
                    .or_else(|| trimmed.strip_prefix("content-length:"))
                {
                    let len: usize = match cl_str.trim().parse() {
                        Ok(v) if v <= 64 * 1024 * 1024 => v,
                        _ => continue,
                    };
                    // Drain remaining HTTP/LSP headers until blank line
                    loop {
                        let mut hdr = String::new();
                        match reader.read_line(&mut hdr).await {
                            Ok(0) | Err(_) => break,
                            Ok(_) if hdr.trim().is_empty() => break,
                            Ok(_) => {}
                        }
                    }
                    let mut body_bytes = vec![0u8; len];
                    if reader.read_exact(&mut body_bytes).await.is_err() {
                        break;
                    }
                    (String::from_utf8_lossy(&body_bytes).into_owned(), true)
                } else {
                    (trimmed.to_string(), false)
                };

                let resp_str = match post_local_mcp(&host, port, &path, &payload).await {
                    Ok(body) => body,
                    Err(e) => {
                        // Never silently hang on connection refused: return JSON-RPC error if request has an `id`!
                        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&payload) {
                            if let Some(id) = v.get("id") {
                                serde_json::json!({
                                    "jsonrpc": "2.0",
                                    "id": id,
                                    "error": {
                                        "code": -32002,
                                        "message": format!(
                                            "Cannot reach Ouranix engine at {}:{}{}: {}. Please start Ouranix first (start_ouranix.bat / start_ouranix.command / ouranix serve --port {}).",
                                            host, port, path, e, port
                                        )
                                    }
                                })
                                .to_string()
                            } else {
                                String::new()
                            }
                        } else {
                            String::new()
                        }
                    }
                };

                let out = resp_str.trim();
                if !out.is_empty() {
                    if use_content_length {
                        let frame = format!("Content-Length: {}\r\n\r\n{}", out.len(), out);
                        let _ = stdout.write_all(frame.as_bytes()).await;
                    } else {
                        let _ = stdout.write_all(out.as_bytes()).await;
                        let _ = stdout.write_all(b"\n").await;
                    }
                    let _ = stdout.flush().await;
                }
            }
        }
        Commands::Setup { client, port, world } => {
            print_setup(&client, port, world.as_deref());
        }
    }
}

async fn run_tcp_cli(
    host: &str,
    port: u16,
    world: Option<&str>,
    token: Option<&str>,
    file: Option<&std::path::Path>,
    cmd: Option<&str>,
) -> Result<(), String> {
    let stream = tokio::net::TcpStream::connect((host, port)).await.map_err(|e| {
        format!(
            "Cannot connect to Ouranix Pure-TCP Weak engine at {}:{}: {}. Please start Ouranix first (start_ouranix_weak.bat / ouranix serve).",
            host, port, e
        )
    })?;
    let _ = stream.set_nodelay(true);
    let (r, mut w) = stream.into_split();
    let mut r_lines = BufReader::new(r).lines();
    let mut stdout = tokio::io::stdout();

    if let Some(tok) = token {
        let auth_frame = serde_json::json!({ "op": "auth", "token": tok }).to_string();
        w.write_all(auth_frame.as_bytes()).await.map_err(|e| e.to_string())?;
        w.write_all(b"\n").await.map_err(|e| e.to_string())?;
        w.flush().await.map_err(|e| e.to_string())?;
        if let Ok(Some(resp)) = r_lines.next_line().await
            && !resp.contains("\"ok\":true") {
                return Err(format!("TCP authentication failed: {}", resp));
            }
    }

    let send_one = |raw_line: String| {
        let world_opt = world.map(|s| s.to_string());
        async move {
            let trimmed = raw_line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                return Ok::<Option<String>, String>(None);
            }
            let payload = if let Some(ref wid) = world_opt {
                if let Ok(mut v) = serde_json::from_str::<serde_json::Value>(trimmed) {
                    if let Some(obj) = v.as_object_mut()
                        && !obj.contains_key("world") {
                            obj.insert("world".to_string(), serde_json::Value::String(wid.clone()));
                        }
                    v.to_string()
                } else {
                    trimmed.to_string()
                }
            } else {
                trimmed.to_string()
            };
            Ok(Some(payload))
        }
    };

    if let Some(single) = cmd {
        if let Some(payload) = send_one(single.to_string()).await? {
            w.write_all(payload.as_bytes()).await.map_err(|e| e.to_string())?;
            w.write_all(b"\n").await.map_err(|e| e.to_string())?;
            w.flush().await.map_err(|e| e.to_string())?;
            if let Ok(Some(resp)) = r_lines.next_line().await {
                stdout.write_all(resp.as_bytes()).await.map_err(|e| e.to_string())?;
                stdout.write_all(b"\n").await.map_err(|e| e.to_string())?;
                stdout.flush().await.map_err(|e| e.to_string())?;
            }
        }
        return Ok(());
    }

    if let Some(path) = file {
        let content = std::fs::read_to_string(path)
            .map_err(|e| format!("Failed to read {}: {}", path.display(), e))?;
        for line in content.lines() {
            if let Some(payload) = send_one(line.to_string()).await? {
                w.write_all(payload.as_bytes()).await.map_err(|e| e.to_string())?;
                w.write_all(b"\n").await.map_err(|e| e.to_string())?;
                w.flush().await.map_err(|e| e.to_string())?;
                if let Ok(Some(resp)) = r_lines.next_line().await {
                    stdout.write_all(resp.as_bytes()).await.map_err(|e| e.to_string())?;
                    stdout.write_all(b"\n").await.map_err(|e| e.to_string())?;
                    stdout.flush().await.map_err(|e| e.to_string())?;
                }
            }
        }
        return Ok(());
    }

    let mut stdin_lines = BufReader::new(tokio::io::stdin()).lines();
    while let Ok(Some(line)) = stdin_lines.next_line().await {
        if let Some(payload) = send_one(line).await? {
            w.write_all(payload.as_bytes()).await.map_err(|e| e.to_string())?;
            w.write_all(b"\n").await.map_err(|e| e.to_string())?;
            w.flush().await.map_err(|e| e.to_string())?;
            match r_lines.next_line().await {
                Ok(Some(resp)) => {
                    stdout.write_all(resp.as_bytes()).await.map_err(|e| e.to_string())?;
                    stdout.write_all(b"\n").await.map_err(|e| e.to_string())?;
                    stdout.flush().await.map_err(|e| e.to_string())?;
                }
                Ok(None) => break,
                Err(e) => return Err(e.to_string()),
            }
        }
    }
    Ok(())
}

fn decode_http_chunked(raw: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut pos = 0usize;
    while pos < raw.len() {
        let Some(rel_end) = raw[pos..].windows(2).position(|w| w == b"\r\n") else {
            break;
        };
        let size_line = String::from_utf8_lossy(&raw[pos..pos + rel_end]);
        let hex_part = size_line.split(';').next().unwrap_or("").trim();
        let Ok(chunk_len) = usize::from_str_radix(hex_part, 16) else {
            break;
        };
        pos += rel_end + 2;
        if chunk_len == 0 {
            break;
        }
        let end = (pos + chunk_len).min(raw.len());
        out.extend_from_slice(&raw[pos..end]);
        pos = end;
        if pos + 2 <= raw.len() && &raw[pos..pos + 2] == b"\r\n" {
            pos += 2;
        }
    }
    out
}

async fn post_local_mcp(host: &str, port: u16, path: &str, body: &str) -> std::io::Result<String> {
    use tokio::io::AsyncReadExt;
    let mut stream = tokio::net::TcpStream::connect((host, port)).await?;
    let req = format!(
        "POST {} HTTP/1.1\r\nHost: {}:{}\r\nContent-Type: application/json\r\nAccept: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        path,
        host,
        port,
        body.len(),
        body
    );
    stream.write_all(req.as_bytes()).await?;
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).await?;
    let Some(hdr_end) = raw.windows(4).position(|w| w == b"\r\n\r\n") else {
        return Ok(String::new());
    };
    let headers_str = String::from_utf8_lossy(&raw[..hdr_end]);
    let status_line = headers_str.lines().next().unwrap_or("");
    if status_line.contains(" 202 ") || status_line.contains(" 204 ") {
        return Ok(String::new());
    }
    let is_chunked = headers_str
        .lines()
        .any(|l| l.to_ascii_lowercase().starts_with("transfer-encoding:") && l.to_ascii_lowercase().contains("chunked"));
    let body_bytes = &raw[hdr_end + 4..];
    if is_chunked {
        Ok(String::from_utf8_lossy(&decode_http_chunked(body_bytes)).into_owned())
    } else {
        Ok(String::from_utf8_lossy(body_bytes).into_owned())
    }
}

#[cfg(test)]
mod main_tests {
    use super::{decode_http_chunked, resolve_bind_host, Cli, Commands};
    use clap::Parser;

    #[test]
    fn test_decode_http_chunked_for_mcp_stdio() {
        let raw = b"7\r\n{\"ok\":t\r\n5\r\nrue}\n\r\n0\r\n\r\n";
        let decoded = decode_http_chunked(raw);
        assert_eq!(String::from_utf8(decoded).unwrap(), "{\"ok\":true}\n");
    }

    #[test]
    fn test_resolve_bind_host_respects_explicit_loopback_with_allow_remote() {
        assert_eq!(resolve_bind_host(None, false), "127.0.0.1");
        assert_eq!(resolve_bind_host(None, true), "0.0.0.0");
        assert_eq!(
            resolve_bind_host(Some("127.0.0.1".to_string()), true),
            "127.0.0.1",
            "Explicit --host 127.0.0.1 must stay loopback even when --allow-remote is set"
        );
        assert_eq!(
            resolve_bind_host(Some("192.168.1.20".to_string()), true),
            "192.168.1.20"
        );

        // Verify Clap parses explicit --host 127.0.0.1 --allow-remote --trusted-proxy cleanly
        let parsed = Cli::try_parse_from([
            "ouranix",
            "serve",
            "--host",
            "127.0.0.1",
            "--allow-remote",
            "--trusted-proxy",
        ])
        .expect("clap parse");
        match parsed.cmd {
            Some(Commands::Serve { host, allow_remote, trusted_proxy, .. }) => {
                assert_eq!(host.as_deref(), Some("127.0.0.1"));
                assert!(allow_remote);
                assert!(trusted_proxy);
                assert_eq!(resolve_bind_host(host, allow_remote), "127.0.0.1");
            }
            _ => panic!("expected Serve subcommand"),
        }

        // Verify omitted --host with --allow-remote resolves to 0.0.0.0
        let parsed_default = Cli::try_parse_from(["ouranix", "serve", "--allow-remote"]).expect("clap parse");
        match parsed_default.cmd {
            Some(Commands::Serve { host, allow_remote, trusted_proxy, .. }) => {
                assert!(host.is_none());
                assert!(allow_remote);
                assert!(!trusted_proxy);
                assert_eq!(resolve_bind_host(host, allow_remote), "0.0.0.0");
            }
            _ => panic!("expected Serve subcommand"),
        }
    }
}
