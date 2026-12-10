// Copyright (c) 2026 Ouranix Contributors
// SPDX-License-Identifier: AGPL-3.0-or-later
// Additional Permissions under GNU AGPL v3 Section 7 (User-Created Outputs Exception):
// See the "Additional Permissions" addendum at the end of the root LICENSE file.

use clap::{CommandFactory, FromArgMatches, Parser, Subcommand};
use ouranix::projects::WorkflowManager;
use ouranix::server::{AppState, build_router};
use ouranix::{
    audit_log, base_atlas, connect, env_config, gpu, library, mods, server, tcp_weak, weak_mode,
};
use parking_lot::RwLock;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

mod launcher;
mod update;

#[derive(Parser)]
#[command(
    name = "ouranix",
    version,
    about = concat!("Ouranix v", env!("CARGO_PKG_VERSION"), " (AGPL-3.0) — Native Rust + wgpu Minecraft Java (1.20.1/1.21.1/1.21.11/26.3 + Litematica v7) 3D Studio, MCP Server (progressive default; full legacy/debug only), Pure-TCP Transport, and Offline Renderer")
)]
struct Cli {
    /// Runtime data root (or OURANIX_DATA_DIR); release builds default to the executable directory
    #[arg(long, global = true)]
    data_dir: Option<PathBuf>,
    /// Open Studio after binding HTTP (OURANIX_NO_BROWSER=1 suppresses browser launch)
    #[arg(long, global = true)]
    open_browser: bool,
    #[command(subcommand)]
    cmd: Option<Commands>,
}

#[derive(Subcommand)]
enum Commands {
    /// Check upstream Releases and install a newer executable after confirmation
    Update,
    /// Run live Ouranix multi-workflow Rust engine + Hardware GPU Offload + Ouranix Studio 3D viewport + MCP HTTP (/mcp)
    Serve {
        // Launchers prepend defaults; explicit user options must win.
        #[arg(long, default_value_t = 7860, overrides_with = "port")]
        port: u16,
        /// Bind IP/host (defaults to `127.0.0.1` in local-only mode, or `0.0.0.0` when `--allow-remote` is set without `--host`; pass `--host 127.0.0.1 --allow-remote` to bind loopback-only behind a reverse proxy or SSH tunnel)
        #[arg(long)]
        host: Option<String>,
        /// Disable automatic hardware GPU compute offload and force pure CPU Rayon fallback
        #[arg(long, default_value_t = false)]
        no_gpu: bool,
        /// Default MCP tool profile: `progressive` (default ~16 KB / 15 tools + on-demand `ouranix_discover_tools`) or `full` (legacy/debug only: complete 51-tool upfront manifest). (`weak` is retired -> 410 Gone.)
        #[arg(long, default_value = "progressive", overrides_with = "profile")]
        profile: String,
        /// Native Pure-TCP NDJSON server port (0 disables; script/eval transport). Zero MCP overhead; shares live Ouranix Studio 3D state.
        #[arg(long, default_value_t = 7861, overrides_with = "tcp_port")]
        tcp_port: u16,
        /// Explicitly allow non-local (LAN/WAN) access: relaxes Host/Origin local-only guard and defaults `--host` to `0.0.0.0` if omitted (explicit `--host 127.0.0.1` stays loopback-only). Combine with `--auth-token` for protected remote access.
        #[arg(long, default_value_t = false)]
        allow_remote: bool,
        /// Trust the rightmost proxy-appended `X-Forwarded-For` IP (only from loopback/private proxy peers) for HTTP rate-limiting and audit attribution. Default false: always key strictly on socket peer IP.
        #[arg(long, default_value_t = false)]
        trusted_proxy: bool,
        /// Optional bearer/header secret token (`OURANIX_AUTH_TOKEN` env also supported) required on `/mcp`, `/sse`, `/api/*`, `/ws` and Pure-TCP `:7861`.
        #[arg(long)]
        auth_token: Option<String>,
        /// Optional path to a local official Minecraft client `.jar` (also supports `OURANIX_MC_JAR` env) for client-side vanilla texture extraction.
        #[arg(long)]
        mc_jar: Option<PathBuf>,
        /// Override embedded frontend with an external web directory (or OURANIX_WEB_DIR)
        #[arg(long)]
        web_dir: Option<PathBuf>,
        /// Maximum number of worlds kept resident in RAM (`0` = unlimited). Excess idle worlds auto-offload to disk via LRU.
        #[arg(long, default_value_t = 8)]
        max_resident_worlds: usize,
        /// Per-world maximum Undo stack depth (`1..=256`, default `32`).
        #[arg(long, default_value_t = 32)]
        max_undo_depth: usize,
        /// Safe Mode: skips third-party mods/resource packs, forces CPU Rayon fallback, suppresses crash auto-recovery, and isolates any corrupted world files so the server always boots cleanly.
        #[arg(long, default_value_t = false)]
        safe_mode: bool,
    },
    /// Send NDJSON commands directly to the Pure-TCP transport (default 127.0.0.1:7861) with zero MCP overhead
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
        /// Optional MCP profile override (`progressive` default | `full` legacy/debug only; `weak` is retired)
        #[arg(long)]
        profile: Option<String>,
    },
    /// Interactive agent MCP & Ouranix-skills configurator (Codex / Claude Code / OpenCode / Antigravity(Gemini) / Pi / Oh My Pi (omp.sh))
    Connect {
        /// Skip interactive menu and connect directly to an agent (codex | claude | opencode | antigravity | pi | omp | later)
        #[arg(long)]
        agent: Option<String>,
        /// Skip skills confirmation prompt (`true` installs skills, `false` skips)
        #[arg(long)]
        skills: Option<bool>,
        /// Ouranix HTTP host for MCP endpoint
        #[arg(long, default_value = "127.0.0.1")]
        host: String,
        /// Ouranix HTTP port for MCP endpoint (honors OURANIX_PORT from env / .env / configs/ouranix.env)
        #[arg(long, default_value_t = 7860)]
        port: u16,
        /// Optional default workflow/world ID appended as `?world=<id>`
        #[arg(long)]
        world: Option<String>,
        /// Optional auth token override (also reads OURANIX_AUTH_TOKEN from env / .env / configs/ouranix.env)
        #[arg(long)]
        auth_token: Option<String>,
        /// Persist `--auth-token` into `configs/ouranix.env` for future launches
        #[arg(long, default_value_t = false)]
        save_token: bool,
        /// Preview actions without modifying any files
        #[arg(long, default_value_t = false)]
        dry_run: bool,
        /// Run a fast (<=60s, zero-GPU, zero-client-JAR) starter house smoke build after connecting
        #[arg(long, default_value_t = false)]
        smoke: bool,
    },
    /// Print ready-to-use MCP configuration snippets (all | claude | codex | cursor | windsurf | gemini | opencode | pi | omp | vscode | cline | claude-desktop | cherry | zed | trae | continue | antigravity | http | sse | stdio)
    Setup {
        #[arg(default_value = "all")]
        client: String,
        #[arg(long, default_value_t = 7860)]
        port: u16,
        #[arg(long)]
        world: Option<String>,
    },
    /// Headless batch structural/craft/enclosure/attachment audit for .ouranix/.litematic/.schem/.schematic/.nbt/world files
    Audit {
        /// Input world or schematic file/directory (.ouranix, .litematic, .schem, .schematic, .nbt, .mca, or MC save dir)
        file: PathBuf,
        /// Emit machine-readable JSON report to stdout
        #[arg(long, default_value_t = false)]
        json: bool,
        /// Audit mode: all | craft | enclosure | floating | micro
        #[arg(long, default_value = "all")]
        mode: String,
        /// Exit with status code 2 when audit verdict is FAIL / has defects
        #[arg(long, default_value_t = false)]
        fail_on_error: bool,
        /// Opt-in offline benchmark regression score (`structural_score`); never exposed via MCP
        #[arg(long, default_value_t = false)]
        benchmark_score: bool,
        /// Optional path to a local official Minecraft client `.jar`
        #[arg(long)]
        mc_jar: Option<PathBuf>,
    },
    /// Headless offline PNG render for .ouranix/.litematic/.schem/.schematic/.nbt/world files
    Render {
        /// Input world or schematic file/directory
        file: PathBuf,
        /// Output PNG file path
        #[arg(long, short = 'o')]
        out: PathBuf,
        /// Output image width in pixels (160..3840)
        #[arg(long, default_value_t = 1280)]
        width: u32,
        /// Output image height in pixels (120..2160)
        #[arg(long, default_value_t = 720)]
        height: u32,
        /// Named view preset: front_right | front_left | front | back | left | right | top | turnaround
        #[arg(long, default_value = "front_right")]
        view: String,
        /// Render quality: standard | vanilla | cinematic
        #[arg(long, default_value = "standard")]
        quality: String,
        /// Time of day lighting: day | sunset | night
        #[arg(long, default_value = "day")]
        time_of_day: String,
        /// Disable GPU compute offload and force pure CPU Rayon renderer
        #[arg(long, default_value_t = false)]
        no_gpu: bool,
        /// Optional path to a local official Minecraft client `.jar`
        #[arg(long)]
        mc_jar: Option<PathBuf>,
    },
    /// Headless batch exporter for blueprint-html, glb, or survival bom (Markdown/CSV)
    Export {
        /// Input world or schematic file/directory
        file: PathBuf,
        /// Target export format: blueprint-html | glb | bom
        #[arg(long, short = 'f')]
        format: String,
        /// Optional output file path or directory (defaults to ./exports)
        #[arg(long, short = 'o')]
        out: Option<PathBuf>,
        /// Optional output stem / display name
        #[arg(long)]
        name: Option<String>,
        /// For --format bom: md (default) or csv
        #[arg(long, default_value = "md")]
        bom_format: String,
        /// Optional path to a local official Minecraft client `.jar`
        #[arg(long)]
        mc_jar: Option<PathBuf>,
    },
    /// Run a one-shot environment diagnostic check (ffmpeg, client_jars, GPU vs CPU fallback, ports 7860/7861, data-dir & project integrity)
    Doctor {
        /// Emit machine-readable JSON report to stdout
        #[arg(long, default_value_t = false)]
        json: bool,
        /// Host to probe for port occupancy
        #[arg(long, default_value = "127.0.0.1")]
        host: String,
        /// HTTP/Studio/MCP port to check
        #[arg(long, default_value_t = 7860)]
        port: u16,
        /// Pure-TCP NDJSON transport port to check (0 skips)
        #[arg(long, default_value_t = 7861)]
        tcp_port: u16,
        /// Skip GPU probe and test CPU Rayon fallback status
        #[arg(long, default_value_t = false)]
        no_gpu: bool,
    },
    /// Export a secret-redacted local diagnostic ZIP bundle (doctor report + last 50 tool calls + audit tail + project health) for bug reports
    Diag {
        /// Output ZIP file path (defaults to `./ouranix-diag-v<ver>-<ts>.zip`)
        #[arg(long, short = 'o')]
        out: Option<PathBuf>,
        /// Running Ouranix server host to fetch live in-memory 50-call ring buffer from
        #[arg(long, default_value = "127.0.0.1")]
        host: String,
        /// Running Ouranix server HTTP port
        #[arg(long, default_value_t = 7860)]
        port: u16,
        /// Pure-TCP port to check inside doctor report
        #[arg(long, default_value_t = 7861)]
        tcp_port: u16,
        /// Optional auth token (or OURANIX_AUTH_TOKEN) when querying a token-protected live server
        #[arg(long)]
        token: Option<String>,
        /// Skip GPU probe inside doctor report
        #[arg(long, default_value_t = false)]
        no_gpu: bool,
        /// Emit machine-readable JSON summary to stdout
        #[arg(long, default_value_t = false)]
        json: bool,
    },
    /// Deterministically replay a `.recipe.json` (`ouranix.recipe.v1`) build offline in-process, with optional audit, export & render
    Replay {
        /// Path to a `.recipe.json` build recipe
        recipe: PathBuf,
        /// Output directory for exported files (defaults to `<data_dir>/exports`)
        #[arg(long, short = 'o')]
        out: Option<PathBuf>,
        /// Export format(s) after replay (repeatable or comma-separated: ouranix | litematic | schem | world | blueprint-html | all)
        #[arg(long, short = 'e', value_delimiter = ',')]
        export: Vec<String>,
        /// Optional output PNG path to render after replay
        #[arg(long)]
        render: Option<PathBuf>,
        /// Render view preset when `--render` is set
        #[arg(long, default_value = "front_right")]
        view: String,
        /// Render quality when `--render` is set: standard | vanilla | cinematic
        #[arg(long, default_value = "standard")]
        quality: String,
        /// Render width when `--render` is set
        #[arg(long, default_value_t = 1280)]
        width: u32,
        /// Render height when `--render` is set
        #[arg(long, default_value_t = 720)]
        height: u32,
        /// Optional seed override (replaces `recipe.seed`)
        #[arg(long)]
        seed: Option<u64>,
        /// Run `audit_craft` after replay and include results in report
        #[arg(long, default_value_t = false)]
        audit: bool,
        /// Exit with status code 2 if `expected_metrics` in the recipe do not match
        #[arg(long, default_value_t = false)]
        strict: bool,
        /// Force pure CPU Rayon renderer if `--render` is set
        #[arg(long, default_value_t = false)]
        no_gpu: bool,
        /// Emit machine-readable JSON report to stdout
        #[arg(long, default_value_t = false)]
        json: bool,
        /// Optional path to a local official Minecraft client `.jar`
        #[arg(long)]
        mc_jar: Option<PathBuf>,
    },
}

fn resolve_web_dir(explicit: Option<PathBuf>, root: &std::path::Path) -> Result<PathBuf, String> {
    let explicit = explicit.or_else(|| {
        std::env::var_os("OURANIX_WEB_DIR")
            .filter(|path| !path.is_empty())
            .map(PathBuf::from)
    });
    if let Some(path) = explicit {
        let path = path
            .canonicalize()
            .map_err(|e| format!("Invalid --web-dir {}: {e}", path.display()))?;
        if !path.join("index.html").is_file() {
            return Err(format!(
                "--web-dir must contain index.html: {}",
                path.display()
            ));
        }
        return Ok(path);
    }
    if (cfg!(debug_assertions) || !cfg!(feature = "embed-web"))
        && root.join("web/index.html").is_file()
    {
        return Ok(root.join("web"));
    }
    if !cfg!(feature = "embed-web") {
        return Err(
            "Built without embed-web; pass --web-dir <directory> or set OURANIX_WEB_DIR."
                .to_string(),
        );
    }
    Ok(PathBuf::new())
}

fn print_setup(client: &str, port: u16, world: Option<&str>) {
    let default_exe = if cfg!(windows) {
        "ouranix.exe"
    } else {
        "./ouranix"
    };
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
        println!(
            "\n=== 通用 MCP 接入端点（支持任意兼容 MCP 协议的 CLI / IDE / Agent Harness） ==="
        );
        println!(
            "  Streamable HTTP (2025-03-26 / 2025-06-18 / 2025-11-25): {}",
            http_url
        );
        println!(
            "  Legacy SSE      (2024-11-05):                           {}",
            sse_url
        );
        println!(
            "  Stdio Bridge    (任意 Stdio 客户端):                     {} mcp-stdio --port {}{}",
            exe_s,
            port,
            world.map(|w| format!(" --world {}", w)).unwrap_or_default()
        );
        println!(
            "  Pure-TCP        (脚本/评测零MCP纯TCP直连 / Python SDK):   tcp://127.0.0.1:7861 (NDJSON | {} tcp | python ouranix_tcp.py)",
            exe_s
        );
    }
    if show_all || c == "claude" || c == "claudecode" || c == "claude-code" {
        matched = true;
        println!("\n=== Claude Code (CLI / .mcp.json) ===");
        println!(
            "HTTP 一键挂载: claude mcp add --transport http ouranix {}",
            http_url
        );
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
    if show_all || c == "cline" || c == "roo" || c == "roo-code" || c == "kilo" || c == "kilo-code"
    {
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
    if show_all || c == "pi" || c == "pi-agent" {
        matched = true;
        println!("\n=== Pi (~/.pi/agent/mcp.json, requires `pi install npm:pi-mcp-adapter`) ===");
        println!(
            "{{\n  \"mcpServers\": {{\n    \"ouranix\": {{\n      \"url\": \"{}\"\n    }}\n  }}\n}}",
            http_url
        );
    }
    if show_all || c == "omp" || c == "omp.sh" || c == "oh-my-pi" || c == "ohmypi" {
        matched = true;
        println!(
            "\n=== Oh My Pi / omp.sh (~/.omp/agent/mcp.json or project .omp/mcp.json; skills in ~/.omp/agent/skills/) ==="
        );
        println!(
            "{{\n  \"mcpServers\": {{\n    \"ouranix\": {{\n      \"type\": \"http\",\n      \"url\": \"{}\"\n    }}\n  }}\n}}",
            http_url
        );
    }
    if !matched {
        println!(
            "未识别的客户端名称 `{}`。可选: all | claude | codex | cursor | windsurf | gemini | opencode | pi | omp | vscode | cline | claude-desktop | cherry | zed | trae | continue | antigravity | http | sse | stdio",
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

/// Generate a 128-bit hex one-time session token seeded from the OS CSPRNG via `RandomState`
/// (which draws fresh OS entropy via `BCryptGenRandom` on Windows / `getrandom` on Unix per call).
fn generate_ephemeral_token() -> String {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    use std::time::{SystemTime, UNIX_EPOCH};

    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let pid = std::process::id();
    let mut out = String::with_capacity(32);
    for round in 0u64..2 {
        let mut h = RandomState::new().build_hasher();
        h.write_u64(round);
        h.write_u128(nanos);
        h.write_u32(pid);
        out.push_str(&format!("{:016x}", h.finish()));
    }
    out
}

#[tokio::main]
async fn main() {
    let matches = Cli::command().get_matches();
    let cli = Cli::from_arg_matches(&matches).unwrap_or_else(|e| e.exit());
    let sub_matches = matches.subcommand().map(|(_, m)| m);
    let cli_arg_explicit = |name: &str| -> bool {
        sub_matches
            .and_then(|m| m.value_source(name))
            .is_some_and(|src| src == clap::parser::ValueSource::CommandLine)
    };

    let cwd = std::env::current_dir().ok();
    let pre_env = env_config::EnvConfig::load(cwd.as_deref(), None);
    let data_dir_arg = cli
        .data_dir
        .or_else(|| pre_env.get("OURANIX_DATA_DIR").map(PathBuf::from));
    let root = ouranix::runtime::resolve_data_dir(data_dir_arg).unwrap_or_else(|error| {
        eprintln!("[Ouranix] Cannot resolve data directory: {error}");
        std::process::exit(1);
    });
    let env_cfg = env_config::EnvConfig::load(cwd.as_deref(), Some(&root));
    if !matches!(
        cli.cmd.as_ref(),
        Some(
            Commands::Tcp { .. }
                | Commands::McpStdio { .. }
                | Commands::Setup { .. }
                | Commands::Connect { .. }
                | Commands::Doctor { .. }
                | Commands::Update
                | Commands::Diag { .. }
        )
    ) && let Err(error) = ouranix::runtime::prepare_data_dir(&root)
    {
        eprintln!(
            "[Ouranix] Cannot initialize data directory {}: {error}. Use --data-dir <writable-directory> or OURANIX_DATA_DIR.",
            root.display()
        );
        std::process::exit(1);
    }

    match cli.cmd.unwrap_or(Commands::Serve {
        port: 7860,
        host: None,
        no_gpu: false,
        profile: "progressive".to_string(),
        tcp_port: 7861,
        allow_remote: false,
        trusted_proxy: false,
        auth_token: None,
        mc_jar: None,
        web_dir: None,
        max_resident_worlds: 8,
        max_undo_depth: 32,
        safe_mode: false,
    }) {
        Commands::Update => {
            if let Err(error) = update::run() {
                eprintln!("[Ouranix Update] {error}");
                std::process::exit(1);
            }
        }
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
            web_dir,
            max_resident_worlds,
            max_undo_depth,
            safe_mode,
        } => {
            let port = if cli_arg_explicit("port") {
                port
            } else {
                env_cfg.get_u16("OURANIX_PORT").unwrap_or(port)
            };
            let tcp_port = if cli_arg_explicit("tcp_port") {
                tcp_port
            } else {
                env_cfg.get_u16("OURANIX_TCP_PORT").unwrap_or(tcp_port)
            };
            let profile = if cli_arg_explicit("profile") {
                profile
            } else {
                env_cfg.get("OURANIX_PROFILE").unwrap_or(profile)
            };
            let allow_remote = if cli_arg_explicit("allow_remote") {
                allow_remote
            } else {
                env_cfg
                    .get_bool("OURANIX_ALLOW_REMOTE")
                    .unwrap_or(allow_remote)
            };
            let trusted_proxy = if cli_arg_explicit("trusted_proxy") {
                trusted_proxy
            } else {
                env_cfg
                    .get_bool("OURANIX_TRUSTED_PROXY")
                    .unwrap_or(trusted_proxy)
            };
            let host = host.or_else(|| env_cfg.get("OURANIX_HOST"));
            let mc_jar = mc_jar.or_else(|| env_cfg.get("OURANIX_MC_JAR").map(PathBuf::from));
            let web_dir = web_dir.or_else(|| env_cfg.get("OURANIX_WEB_DIR").map(PathBuf::from));

            base_atlas::set_mc_jar_override(mc_jar);
            let effective_host = resolve_bind_host(host, allow_remote);
            let mut auto_generated_token = false;
            let mut token_source_label: Option<String> = None;
            let resolved_token = auth_token
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .inspect(|_| {
                    token_source_label = Some("cli:--auth-token".to_string());
                })
                .or_else(|| {
                    env_cfg.auth_token_with_source().map(|(t, src)| {
                        token_source_label = Some(src);
                        t
                    })
                })
                .or_else(|| {
                    if allow_remote {
                        auto_generated_token = true;
                        token_source_label = Some("auto-ephemeral".to_string());
                        Some(generate_ephemeral_token())
                    } else {
                        None
                    }
                });
            if !env_cfg.loaded_files().is_empty() {
                let files_s = env_cfg
                    .loaded_files()
                    .iter()
                    .map(|p| p.display().to_string())
                    .collect::<Vec<_>>()
                    .join(", ");
                eprintln!("[Ouranix] Loaded env config: {}", files_s);
            }
            if !auto_generated_token
                && let (Some(tok), Some(src)) = (&resolved_token, &token_source_label)
            {
                eprintln!(
                    "[Ouranix] Auth token active: {} [source: {}]",
                    env_config::mask_token(tok),
                    src
                );
                if !src.starts_with("cli:")
                    && !src.starts_with("env:")
                    && src != "auto-ephemeral"
                    && let Some(warn) =
                        env_config::audit_plaintext_token_file(std::path::Path::new(src))
                {
                    eprintln!("[Ouranix SECURITY WARN] {warn}");
                }
            }
            if weak_mode::McpProfile::is_retired_weak_query(Some(&profile)) {
                eprintln!("[Ouranix] {}", weak_mode::RETIRED_WEAK_PROFILE_MIGRATION);
                std::process::exit(2);
            }
            let def_prof = weak_mode::McpProfile::parse(Some(&profile))
                .unwrap_or(weak_mode::McpProfile::Progressive);
            weak_mode::set_default_profile(def_prof);
            let assets_dir = root.join("assets");
            let exports_dir = root.join("exports");
            let projects_dir = root.join("projects");
            let mods_dir = root.join("mods");
            let library_dir = root.join("library");
            let client_jars_dir = root.join("client_jars");
            let web_dir = resolve_web_dir(web_dir, &root).unwrap_or_else(|error| {
                eprintln!("[Ouranix] {error}");
                std::process::exit(1);
            });
            eprintln!("[Ouranix] Data directory: {}", root.display());
            eprintln!(
                "[Ouranix] Frontend: {}",
                if web_dir.as_os_str().is_empty() {
                    "embedded".to_string()
                } else {
                    web_dir.display().to_string()
                }
            );
            std::fs::create_dir_all(&exports_dir).ok();
            std::fs::create_dir_all(&projects_dir).ok();
            std::fs::create_dir_all(&mods_dir).ok();
            std::fs::create_dir_all(&library_dir).ok();
            std::fs::create_dir_all(&client_jars_dir).ok();

            let effective_no_gpu = no_gpu || safe_mode;
            if safe_mode {
                eprintln!(
                    "=========================================================================="
                );
                eprintln!("[Ouranix SAFE-MODE] Booting in Safe Mode:");
                eprintln!(
                    "  - Corrupted world files under projects/ are isolated & skipped safely"
                );
                eprintln!(
                    "  - Third-party mods, custom resource packs & crash auto-recovery disabled"
                );
                eprintln!("  - GPU compute disabled (pure CPU Rayon fallback)");
                eprintln!(
                    "=========================================================================="
                );
            }
            let allow_auto_jar = !safe_mode
                && std::env::var("OURANIX_NO_AUTO_MC_JAR")
                    .map(|v| v.trim() != "1" && !v.eq_ignore_ascii_case("true"))
                    .unwrap_or(true);
            // Eliminate 5-6s cold-start connection-refused window: when `assets/atlas.png` is not yet cached,
            // boot instantly with clean-room procedural tiles, bind HTTP immediately, and extract any local
            // Minecraft client `.jar` asynchronously in the background while Studio displays a live loading pill.
            let defer_jar_extract = allow_auto_jar && !assets_dir.join("atlas.png").is_file();
            let mod_reg = if safe_mode {
                mods::ModRegistry::init_safe_mode(assets_dir.clone(), mods_dir)
            } else if defer_jar_extract {
                let r =
                    mods::ModRegistry::init_with_auto_mc_jar(assets_dir.clone(), mods_dir, false);
                r.atlas_loading
                    .store(true, std::sync::atomic::Ordering::Release);
                r
            } else {
                mods::ModRegistry::init_with_auto_mc_jar(
                    assets_dir.clone(),
                    mods_dir,
                    allow_auto_jar,
                )
            };
            let boot_atlas_source = if defer_jar_extract {
                "正在后台扫描并提取本机 Minecraft 客户端 .jar...".to_string()
            } else {
                mod_reg.atlas_source.clone()
            };
            let boot_atlas_fallback = !defer_jar_extract
                && mod_reg.atlas_is_fallback
                && mod_reg.active_resource_pack.is_none();
            let boot_client_jars_dir = mod_reg.client_jars_dir.clone();
            let gpu_st = gpu::init_gpu(&assets_dir, !effective_no_gpu);
            let boot_mod_count = mod_reg.mods.len();
            let boot_mod_blocks = mod_reg.blocks.len();
            let boot_custom_heads = mod_reg.custom_heads.len();
            if boot_mod_count > 0 || boot_custom_heads > 0 || mod_reg.active_resource_pack.is_some()
            {
                gpu::reload_gpu_atlas(
                    &mod_reg.atlas_rgba,
                    mod_reg.grid_cols,
                    mod_reg.tile_px,
                    mod_reg.atlas_px,
                );
            }
            let lib_mgr =
                library::AssetLibrary::init(library_dir, assets_dir.clone(), Some(&mod_reg));
            let boot_lib_count = lib_mgr.index.len();
            let mods = Arc::new(ouranix::lock_order::ModsRwLock::new(mod_reg));
            let library = Arc::new(ouranix::lock_order::LibraryRwLock::new(lib_mgr));
            let workflows = WorkflowManager::init_with_safe_mode(
                assets_dir.clone(),
                projects_dir,
                mods.clone(),
                safe_mode,
            );
            workflows.set_memory_limits(max_resident_worlds, max_undo_depth);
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
                eprintln!(
                    "=========================================================================="
                );
                eprintln!("[AUDIT WARNING] Structured audit log is NOT writable at startup!");
                eprintln!("  {}", e);
                eprintln!("  Tool calls and HTTP mutations will still execute, but audit records");
                eprintln!("  will fail and increment `audit.write_failures` in GET /api/info.");
                eprintln!(
                    "=========================================================================="
                );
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
                http_inflight_sem: Arc::new(tokio::sync::Semaphore::new(
                    server::DEFAULT_HTTP_MAX_CONCURRENT,
                )),
                http_rate_limiter: Arc::new(parking_lot::Mutex::new(
                    server::HttpRateLimiter::for_mode(allow_remote),
                )),
                tcp_part_ledger: Arc::new(tcp_weak::TcpPartLedger::new()),
                capture_dedup: Arc::new(ouranix::mcp::CaptureDedupCache::new()),
                weak_ledger: Arc::new(weak_mode::WeakLedger::new()),
                mutation_ledger: Arc::new(ouranix::mcp::MutationLedger::new()),
                auth_exchange: Arc::new(parking_lot::Mutex::new(
                    ouranix::server::AuthExchangeStore::new(),
                )),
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
                    let _ = tokio::task::spawn_blocking(move || {
                        st.workflows.run_idle_autosave_pass(15)
                    })
                    .await;
                }
            });

            let state_bg_atlas = state.clone();
            let state_shutdown = state.clone();
            let app = build_router(state);
            let addr = format!("{}:{}", effective_host, port);
            let listener = tokio::net::TcpListener::bind(&addr)
                .await
                .unwrap_or_else(|e| panic!("Failed to bind {}: {}", addr, e));
            if defer_jar_extract {
                tokio::spawn(async move {
                    let assets_p = state_bg_atlas.assets_dir.clone();
                    let loaded_res = tokio::task::spawn_blocking(move || {
                        base_atlas::load_or_synthesize_base_atlas_ex(&assets_p, true)
                    })
                    .await;
                    let (is_fb, src, cols, ver) = match loaded_res {
                        Ok(loaded) => {
                            let mut m = state_bg_atlas.mods.write();
                            let out = m.apply_loaded_base_atlas(loaded);
                            m.atlas_loading
                                .store(false, std::sync::atomic::Ordering::Release);
                            out
                        }
                        Err(_) => {
                            let m = state_bg_atlas.mods.read();
                            m.atlas_loading
                                .store(false, std::sync::atomic::Ordering::Release);
                            (
                                m.atlas_is_fallback,
                                m.atlas_source.clone(),
                                m.grid_cols,
                                m.atlas_version,
                            )
                        }
                    };
                    if !is_fb {
                        eprintln!(
                            "[Ouranix] 后台原版贴图提取完成 -> {} (atlas v{}, {} cols)",
                            src, ver, cols
                        );
                    }
                    let msg = serde_json::json!({
                        "type": "atlas_ready",
                        "is_fallback": is_fb,
                        "source": src,
                        "atlas_version": ver,
                        "atlas_grid_cols": cols,
                    })
                    .to_string();
                    state_bg_atlas.workflows.broadcast_text_all(&msg);
                });
            }
            let gpu_label = if gpu_st.enabled {
                format!(
                    "ENABLED ({} via {} · {})",
                    gpu_st.adapter_name, gpu_st.backend, gpu_st.device_type
                )
            } else {
                "CPU Rayon Fallback".to_string()
            };
            let tcp_label = if tcp_port > 0 {
                format!("tcp://{}:{}", effective_host, tcp_port)
            } else {
                "DISABLED".to_string()
            };
            let access_label = match (allow_remote, resolved_token.is_some(), auto_generated_token)
            {
                (false, false, _) => "Local-Only (strict Host/Origin guard)".to_string(),
                (false, true, _) => "Local-Only + Auth-Token".to_string(),
                (true, true, true) => {
                    "REMOTE ENABLED (--allow-remote + Auto Ephemeral Token)".to_string()
                }
                (true, true, false) => "REMOTE ENABLED (--allow-remote + Auth-Token)".to_string(),
                (true, false, _) => unreachable!("--allow-remote always enforces an auth token"),
            };
            if auto_generated_token && let Some(ref tok) = resolved_token {
                eprintln!(
                    "=========================================================================="
                );
                eprintln!("[SECURITY] --allow-remote enabled without --auth-token.");
                eprintln!("  Unauthenticated remote exposure is disabled by default.");
                eprintln!("  Generated one-time session token: {}", tok);
                eprintln!(
                    "  Pass `Authorization: Bearer {}` (HTTP/MCP) or `--token {}` (TCP).",
                    tok, tok
                );
                eprintln!("  Set --auth-token <SECRET> or OURANIX_AUTH_TOKEN for a fixed secret.");
                eprintln!(
                    "=========================================================================="
                );
            }
            if boot_atlas_fallback {
                eprintln!(
                    "=========================================================================="
                );
                eprintln!(
                    "[Ouranix 贴图提示] 当前正使用内置程序化兼容贴图（未检测到本地 Minecraft 客户端 .jar）。"
                );
                eprintln!("  如需加载原版高清方块贴图，请任选其一：");
                eprintln!(
                    "  1. 将你的客户端 .jar（如 1.21.11.jar）放入目录: {}",
                    boot_client_jars_dir.display()
                );
                eprintln!(
                    "  2. 或在浏览器打开 Ouranix Studio (http://{}/) 直接通过弹窗导入 .jar；",
                    addr
                );
                eprintln!(
                    "  3. 或启动时指定 CLI 参数: ouranix serve --mc-jar \"<客户端.jar路径>\""
                );
                eprintln!(
                    "=========================================================================="
                );
            }
            println!(
                "Ouranix v{} (AGPL-3.0) running at http://{}/ (Access: {} | Textures: {} | MCP HTTP: http://{}/mcp | Pure-TCP: {} | MCP SSE: http://{}/sse | Default Profile: {} | MC: 1.20.1/1.21.1/1.21.11/26.3 | GPU: {} | Mods: {} ({} blocks) | Library: {} assets)",
                env!("CARGO_PKG_VERSION"),
                addr,
                access_label,
                boot_atlas_source,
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
            if cli.open_browser {
                launcher::announce(
                    listener.local_addr().expect("bound HTTP address"),
                    def_prof.as_str(),
                    tcp_port,
                );
            }
            let serve_res = axum::serve(
                listener,
                app.into_make_service_with_connect_info::<std::net::SocketAddr>(),
            )
            .await;
            state_shutdown.workflows.mark_clean_shutdown();
            if let Err(e) = serve_res {
                eprintln!("[Ouranix] HTTP server error: {}", e);
                std::process::exit(1);
            }
        }
        Commands::Tcp {
            host,
            port,
            world,
            token,
            file,
            cmd,
        } => {
            let port = if cli_arg_explicit("port") {
                port
            } else {
                env_cfg.get_u16("OURANIX_TCP_PORT").unwrap_or(port)
            };
            let tok = token
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .or_else(|| env_cfg.auth_token());
            if let Err(e) = run_tcp_cli(
                &host,
                port,
                world.as_deref(),
                tok.as_deref(),
                file.as_deref(),
                cmd.as_deref(),
            )
            .await
            {
                eprintln!("[Ouranix TCP CLI] {}", e);
                std::process::exit(1);
            }
        }
        Commands::McpStdio {
            host,
            port,
            world,
            profile,
        } => {
            use tokio::io::AsyncReadExt;
            let port = if cli_arg_explicit("port") {
                port
            } else {
                env_cfg.get_u16("OURANIX_PORT").unwrap_or(port)
            };
            let auth_tok = env_cfg.auth_token();
            let mut reader = BufReader::new(tokio::io::stdin());
            let mut stdout = tokio::io::stdout();
            let mut qparts: Vec<String> = Vec::new();
            if let Some(ref w) = world
                && !w.trim().is_empty()
            {
                qparts.push(format!("world={}", w.trim()));
            }
            if weak_mode::McpProfile::is_retired_weak_query(profile.as_deref()) {
                eprintln!("[Ouranix] {}", weak_mode::RETIRED_WEAK_PROFILE_MIGRATION);
                std::process::exit(2);
            }
            if let Some(ref p) = profile
                && !p.trim().is_empty()
            {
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

                let resp_str = match post_local_mcp(
                    &host,
                    port,
                    &path,
                    &payload,
                    auth_tok.as_deref(),
                )
                .await
                {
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
                                            "Cannot reach Ouranix engine at {}:{}{}: {}. Please start Ouranix first (start_ouranix.bat / ./start_ouranix.sh / ouranix serve --port {}).",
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
        Commands::Connect {
            agent,
            skills,
            host,
            port,
            world,
            auth_token,
            save_token,
            dry_run,
            smoke,
        } => {
            let port = if cli_arg_explicit("port") {
                port
            } else {
                env_cfg.get_u16("OURANIX_PORT").unwrap_or(port)
            };
            let explicit_tok = auth_token
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            let (resolved_tok, tok_source) = if let Some(t) = explicit_tok {
                if save_token && !dry_run {
                    match env_config::save_auth_token_to_configs(&root, &t) {
                        Ok(saved_path) => {
                            println!(
                                "[OK] Saved persistent OURANIX_AUTH_TOKEN ({}) -> {}",
                                env_config::mask_token(&t),
                                saved_path.display()
                            );
                        }
                        Err(e) => {
                            eprintln!("[Ouranix connect] Failed to save token: {e}");
                            std::process::exit(1);
                        }
                    }
                }
                (Some(t), Some("cli:--auth-token".to_string()))
            } else if let Some((t, src)) = env_cfg.auth_token_with_source() {
                (Some(t), Some(src))
            } else {
                (None, None)
            };
            let opts = connect::ConnectOptions {
                version: env!("CARGO_PKG_VERSION").to_string(),
                host,
                port,
                world,
                auth_token: resolved_tok,
                auth_token_source: tok_source,
                preset_agent: agent,
                preset_install_skills: skills,
                data_root: root.clone(),
                dry_run,
                smoke,
            };
            if let Err(e) = connect::run_connect_cli(&opts) {
                eprintln!("[Ouranix connect] {}", e);
                std::process::exit(1);
            }
        }
        Commands::Setup {
            client,
            port,
            world,
        } => {
            let port = if cli_arg_explicit("port") {
                port
            } else {
                env_cfg.get_u16("OURANIX_PORT").unwrap_or(port)
            };
            print_setup(&client, port, world.as_deref());
        }
        Commands::Audit {
            file,
            json,
            mode,
            fail_on_error,
            benchmark_score,
            mc_jar,
        } => {
            base_atlas::set_mc_jar_override(mc_jar);
            let include_bench_score = benchmark_score || weak_mode::benchmark_scoring_enabled();
            match run_cli_audit(&root, &file, &mode, include_bench_score) {
                Ok((report, passed)) => {
                    if json {
                        println!(
                            "{}",
                            serde_json::to_string_pretty(&report)
                                .unwrap_or_else(|_| "{}".to_string())
                        );
                    } else {
                        let budget_txt = report["craft"]["defect_budget"]["summary_ascii"]
                            .as_str()
                            .unwrap_or("STRUCT: N/A");
                        let bench_suffix = report["craft"]["structural_score"]
                            .as_f64()
                            .map(|s| format!(" | Benchmark structural_score: {:.2}", s))
                            .unwrap_or_default();
                        println!(
                            "Ouranix Audit [{}] ({})\n  Verdict: {} (passed={})\n  Blocks: {} | {}{} | Enclosure Score: {} | Floating Clusters: {} | Attachment Violations: {}",
                            file.display(),
                            mode,
                            report["verdict"].as_str().unwrap_or("UNKNOWN"),
                            passed,
                            report["world_info"]["non_air_blocks"].as_u64().unwrap_or(0),
                            budget_txt,
                            bench_suffix,
                            report["enclosure"]["enclosure_score"]
                                .as_i64()
                                .unwrap_or(-1),
                            report["floating"]["floating_clusters"]
                                .as_u64()
                                .unwrap_or(0),
                            report["floating"]["attachment_violation_count"]
                                .as_u64()
                                .unwrap_or(0),
                        );
                    }
                    if fail_on_error && !passed {
                        std::process::exit(2);
                    }
                }
                Err(e) => {
                    if json {
                        println!("{}", serde_json::json!({ "ok": false, "error": e }));
                    } else {
                        eprintln!("[Ouranix Audit] {}", e);
                    }
                    std::process::exit(1);
                }
            }
        }
        Commands::Render {
            file,
            out,
            width,
            height,
            view,
            quality,
            time_of_day,
            no_gpu,
            mc_jar,
        } => {
            base_atlas::set_mc_jar_override(mc_jar);
            match run_cli_render(
                &root,
                &file,
                &out,
                width,
                height,
                &view,
                &quality,
                &time_of_day,
                no_gpu,
            ) {
                Ok(receipt) => {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&receipt).unwrap_or_else(|_| "{}".to_string())
                    );
                }
                Err(e) => {
                    eprintln!("[Ouranix Render] {}", e);
                    std::process::exit(1);
                }
            }
        }
        Commands::Export {
            file,
            format,
            out,
            name,
            bom_format,
            mc_jar,
        } => {
            base_atlas::set_mc_jar_override(mc_jar);
            match run_cli_export(
                &root,
                &file,
                &format,
                out.as_deref(),
                name.as_deref(),
                &bom_format,
            ) {
                Ok(receipt) => {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&receipt).unwrap_or_else(|_| "{}".to_string())
                    );
                }
                Err(e) => {
                    eprintln!("[Ouranix Export] {}", e);
                    std::process::exit(1);
                }
            }
        }
        Commands::Doctor {
            json,
            host,
            port,
            tcp_port,
            no_gpu,
        } => {
            let port = if cli_arg_explicit("port") {
                port
            } else {
                env_cfg.get_u16("OURANIX_PORT").unwrap_or(port)
            };
            let tcp_port = if cli_arg_explicit("tcp_port") {
                tcp_port
            } else {
                env_cfg.get_u16("OURANIX_TCP_PORT").unwrap_or(tcp_port)
            };
            let report = ouranix::doctor::run_doctor(&ouranix::doctor::DoctorOptions {
                data_dir: root.clone(),
                host,
                port,
                tcp_port,
                no_gpu,
                live_server: false,
                safe_mode: false,
            });
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&report).unwrap_or_else(|_| "{}".to_string())
                );
            } else {
                println!("{}", ouranix::doctor::format_doctor_human(&report));
            }
            if !report.ok {
                std::process::exit(1);
            }
        }
        Commands::Diag {
            out,
            host,
            port,
            tcp_port,
            token,
            no_gpu,
            json,
        } => {
            let port = if cli_arg_explicit("port") {
                port
            } else {
                env_cfg.get_u16("OURANIX_PORT").unwrap_or(port)
            };
            let tcp_port = if cli_arg_explicit("tcp_port") {
                tcp_port
            } else {
                env_cfg.get_u16("OURANIX_TCP_PORT").unwrap_or(tcp_port)
            };
            let tok = token
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .or_else(|| env_cfg.auth_token());
            let live = ouranix::diag::try_fetch_live_diag(&host, port, tok.as_deref());
            let (live_reached, recent_calls, workflows_meta) = match live {
                Some((calls, wfs)) => (true, calls, wfs),
                None => (
                    false,
                    ouranix::diag::load_offline_tool_calls_from_audit(
                        &root.join("audit.jsonl"),
                        ouranix::audit_log::TOOL_CALL_RING_CAPACITY,
                    ),
                    Vec::new(),
                ),
            };
            let doctor = ouranix::doctor::run_doctor(&ouranix::doctor::DoctorOptions {
                data_dir: root.clone(),
                host,
                port,
                tcp_port,
                no_gpu,
                live_server: live_reached,
                safe_mode: false,
            });
            let corrupted = doctor.projects.corrupted_worlds.clone();
            let input = ouranix::diag::DiagBundleInput {
                data_dir: root.clone(),
                doctor,
                recent_tool_calls: recent_calls,
                live_server_reached: live_reached,
                workflows: workflows_meta,
                corrupted_worlds: corrupted,
            };
            let out_path = out.unwrap_or_else(|| {
                PathBuf::from(format!(
                    "ouranix-diag-v{}-{}.zip",
                    env!("CARGO_PKG_VERSION"),
                    ouranix::projects::now_unix()
                ))
            });
            match ouranix::diag::build_diag_zip_bytes(&input) {
                Ok(bytes) => {
                    if let Some(parent) = out_path.parent()
                        && !parent.as_os_str().is_empty()
                    {
                        let _ = std::fs::create_dir_all(parent);
                    }
                    if let Err(e) = std::fs::write(&out_path, &bytes) {
                        eprintln!(
                            "[Ouranix Diag] Failed writing '{}': {}",
                            out_path.display(),
                            e
                        );
                        std::process::exit(1);
                    }
                    if json {
                        println!(
                            "{}",
                            serde_json::to_string_pretty(&serde_json::json!({
                                "ok": true,
                                "path": out_path.to_string_lossy(),
                                "bytes": bytes.len(),
                                "live_server_reached": live_reached,
                                "tool_calls_captured": input.recent_tool_calls.len(),
                                "corrupted_worlds": input.corrupted_worlds.len()
                            }))
                            .unwrap_or_else(|_| "{}".to_string())
                        );
                    } else {
                        println!(
                            "[OK] Diagnostic bundle written to {} ({} bytes | live_server={} | tool_calls={} | corrupted_worlds={})\n     Attach this ZIP to your GitHub Issue or QQ Group 1134551346 (contains zero secrets or world dumps).",
                            out_path.display(),
                            bytes.len(),
                            live_reached,
                            input.recent_tool_calls.len(),
                            input.corrupted_worlds.len()
                        );
                    }
                }
                Err(e) => {
                    eprintln!("[Ouranix Diag] {}", e);
                    std::process::exit(1);
                }
            }
        }
        Commands::Replay {
            recipe,
            out,
            export,
            render,
            view,
            quality,
            width,
            height,
            seed,
            audit,
            strict,
            no_gpu,
            json,
            mc_jar,
        } => {
            base_atlas::set_mc_jar_override(mc_jar);
            let parsed = match ouranix::recipe::load_recipe_file(&recipe) {
                Ok(r) => r,
                Err(e) => {
                    if json {
                        println!("{}", serde_json::json!({ "ok": false, "error": e }));
                    } else {
                        eprintln!("[Ouranix Replay] {}", e);
                    }
                    std::process::exit(1);
                }
            };
            let opts = ouranix::recipe::ReplayOptions {
                data_dir: root.clone(),
                seed_override: seed,
                out_dir: out,
                export_formats: export,
                render_out: render,
                render_view: view,
                render_quality: quality,
                render_width: width,
                render_height: height,
                no_gpu,
                run_audit: audit,
                strict,
            };
            match ouranix::recipe::replay_recipe(&parsed, &opts).await {
                Ok(rep) => {
                    if json {
                        println!(
                            "{}",
                            serde_json::to_string_pretty(&rep).unwrap_or_else(|_| "{}".to_string())
                        );
                    } else {
                        let verdict_s = rep
                            .audit
                            .as_ref()
                            .and_then(|a| a.get("verdict"))
                            .and_then(|v| v.as_str())
                            .unwrap_or("SKIPPED");
                        println!(
                            "Ouranix Replay [{}] (seed={}, mc={})\n  Steps: {} | Blocks: {} | States: {} | Parts: {} | Audit: {} | Metrics Matched: {}",
                            rep.name,
                            rep.seed,
                            rep.mc_version,
                            rep.steps_executed,
                            rep.non_air_blocks,
                            rep.unique_states,
                            rep.parts_count,
                            verdict_s,
                            rep.metrics_matched
                        );
                        for m in &rep.metric_mismatches {
                            println!("  [MISMATCH] {}", m);
                        }
                        for e in &rep.exported_files {
                            println!("  [EXPORT] {}", e);
                        }
                        if let Some(ref r) = rep.rendered_png {
                            println!("  [RENDER] {}", r);
                        }
                    }
                    if strict && !rep.metrics_matched {
                        std::process::exit(2);
                    }
                }
                Err(e) => {
                    if json {
                        println!("{}", serde_json::json!({ "ok": false, "error": e }));
                    } else {
                        eprintln!("[Ouranix Replay] {}", e);
                    }
                    std::process::exit(1);
                }
            }
        }
    }
}

/// Load any Ouranix snapshot (`.ouranix`/`.ouranos`), schematic (`.litematic`/`.schem`/`.schematic`/`.nbt`),
/// `.mca` region file, or Minecraft save directory into a standalone headless `World`.
fn load_world_headless(
    root: &std::path::Path,
    src_path: &std::path::Path,
) -> Result<(ouranix::world::World, mods::ModRegistry), String> {
    if !src_path.exists() {
        return Err(format!(
            "Input file or directory does not exist: {}",
            src_path.display()
        ));
    }
    let assets_dir = root.join("assets");
    let mods_dir = root.join("mods");
    let mod_reg = mods::ModRegistry::init(assets_dir.clone(), mods_dir);
    let mut world =
        ouranix::world::World::new_with_auto_mc_jar(&assets_dir, mod_reg.allow_auto_mc_jar);
    world.palette.sync_from_mods(&mod_reg);

    let ext = src_path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if src_path.is_file() && matches!(ext.as_str(), "ouranix" | "ouranos" | "ovz") {
        let bytes = std::fs::read(src_path).map_err(|e| format!("Read snapshot failed: {}", e))?;
        ouranix::projects::decode_world_ovz(&mut world, &bytes)?;
        if world.name.trim().is_empty() || world.name == "Ouranix_Realm" {
            world.name = src_path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("Ouranix_Build")
                .to_string();
        }
    } else {
        let opts = ouranix::import_world::ImportOptions {
            offset: [0, 0, 0],
            crop: None,
            clear_first: true,
            rotate_y: 0,
            mirror_x: false,
            mirror_z: false,
            skip_air: true,
            region: None,
        };
        let _ = ouranix::import_world::import_world_or_schem(&mut world, src_path, &opts)?;
    }
    Ok((world, mod_reg))
}

fn run_cli_audit(
    root: &std::path::Path,
    file: &std::path::Path,
    mode: &str,
    include_benchmark_score: bool,
) -> Result<(serde_json::Value, bool), String> {
    let (mut world, _mods) = load_world_headless(root, file)?;
    let info = world.info();
    let mode_norm = mode.trim().to_ascii_lowercase();

    let mut out = serde_json::Map::new();
    out.insert("ok".into(), serde_json::json!(true));
    out.insert("file".into(), serde_json::json!(file.to_string_lossy()));
    out.insert("mode".into(), serde_json::json!(mode_norm));
    out.insert(
        "world_info".into(),
        serde_json::to_value(&info).unwrap_or(serde_json::json!({})),
    );

    let mut passed = true;
    let mut verdict = "PASS".to_string();

    if matches!(mode_norm.as_str(), "all" | "craft") {
        let craft = weak_mode::run_craft_audit_with_options(
            &world,
            &serde_json::json!({}),
            include_benchmark_score,
        )?;
        let v = craft["verdict"].as_str().unwrap_or("FAIL").to_string();
        if v != "PASS" {
            passed = false;
            verdict = v;
        }
        out.insert("craft".into(), craft);
    }
    if matches!(mode_norm.as_str(), "all" | "enclosure") {
        let enc = ouranix::enclosure::run_enclosure_audit(&world, &serde_json::json!({}))
            .unwrap_or_else(|e| serde_json::json!({ "passed": false, "error": e }));
        if !enc["passed"].as_bool().unwrap_or(false) {
            passed = false;
            if verdict == "PASS" {
                verdict = "FIXABLE".to_string();
            }
        }
        out.insert("enclosure".into(), enc);
    }
    if matches!(mode_norm.as_str(), "all" | "floating") {
        let (fl, _) = ouranix::ops_geom::op_inspect_region(
            &mut world,
            &serde_json::json!({ "mode": "audit_floating", "auto_remove_max_size": 0 }),
        )?;
        if fl["floating_clusters"].as_u64().unwrap_or(0) > 0
            || fl["attachment_violation_count"].as_u64().unwrap_or(0) > 0
        {
            passed = false;
            if verdict == "PASS" {
                verdict = "FIXABLE".to_string();
            }
        }
        out.insert("floating".into(), fl);
    }
    if matches!(mode_norm.as_str(), "all" | "micro") {
        let (micro, _) = ouranix::ops_geom::op_inspect_region(
            &mut world,
            &serde_json::json!({ "mode": "audit_micro" }),
        )?;
        out.insert("micro".into(), micro);
    }
    if !matches!(
        mode_norm.as_str(),
        "all" | "craft" | "enclosure" | "floating" | "micro"
    ) {
        return Err(format!(
            "Unsupported --mode '{}'; expected all | craft | enclosure | floating | micro",
            mode
        ));
    }

    out.insert("verdict".into(), serde_json::json!(verdict));
    out.insert("passed".into(), serde_json::json!(passed));
    Ok((serde_json::Value::Object(out), passed))
}

#[allow(clippy::too_many_arguments)]
fn run_cli_render(
    root: &std::path::Path,
    file: &std::path::Path,
    out: &std::path::Path,
    width: u32,
    height: u32,
    view: &str,
    quality: &str,
    time_of_day: &str,
    no_gpu: bool,
) -> Result<serde_json::Value, String> {
    let (world, mod_reg) = load_world_headless(root, file)?;
    let info = world.info();
    if info.non_air_blocks == 0 {
        return Err("Loaded world is empty (0 non-air blocks); nothing to render".into());
    }
    let assets_dir = root.join("assets");
    let gpu_st = gpu::init_gpu(&assets_dir, !no_gpu);
    if gpu_st.enabled
        && (!mod_reg.mods.is_empty()
            || !mod_reg.custom_heads.is_empty()
            || mod_reg.active_resource_pack.is_some())
    {
        gpu::reload_gpu_atlas(
            &mod_reg.atlas_rgba,
            mod_reg.grid_cols,
            mod_reg.tile_px,
            mod_reg.atlas_px,
        );
    }

    let b = info
        .bounds
        .ok_or("Could not compute world bounds for render")?;
    let bounds = [b.min_x, b.min_y, b.min_z, b.max_x, b.max_y, b.max_z];
    let w = width.clamp(160, 3840);
    let h = height.clamp(120, 2160);
    let q_norm = quality.trim().to_ascii_lowercase();
    let settings = match q_norm.as_str() {
        "vanilla" => gpu::RenderSettings::vanilla(),
        "cinematic" => gpu::RenderSettings::cinematic(),
        _ => gpu::RenderSettings::standard(),
    };

    let v_norm = view.trim().to_ascii_lowercase();
    let (png_bytes, cam_arr, look_arr, renderer) = if v_norm == "turnaround" {
        let (png, _meta) =
            ouranix::raycast::render_turnaround_png(&world, bounds, 52.0, w, h, time_of_day, None);
        let r = if gpu_st.enabled && !no_gpu {
            "gpu_wgpu"
        } else {
            "cpu_fallback"
        };
        (png, [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], r)
    } else {
        let aspect = (w as f32) / (h.max(1) as f32);
        let (cam, look_at, fov, max_dist) =
            ouranix::raycast::camera_for_named_view(bounds, &v_norm, "+z", false, 52.0, aspect);
        let cv = ouranix::raycast::CameraView {
            cam,
            look_at,
            fov_deg: fov,
            width: w,
            height: h,
            max_dist,
            time_of_day,
            clip_y: None,
        };
        let out_meta = ouranix::raycast::render_camera_png_with_meta(&world, &cv, &settings, None);
        (out_meta.bytes, cam, look_at, out_meta.renderer)
    };

    if let Some(parent) = out.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|e| format!("Create output dir failed: {}", e))?;
    }
    std::fs::write(out, &png_bytes)
        .map_err(|e| format!("Write PNG '{}' failed: {}", out.display(), e))?;
    Ok(serde_json::json!({
        "ok": true,
        "file": file.to_string_lossy(),
        "out": out.to_string_lossy(),
        "width": w,
        "height": h,
        "view": v_norm,
        "quality": q_norm,
        "time_of_day": time_of_day,
        "renderer": renderer,
        "cam": cam_arr,
        "look_at": look_arr,
        "bytes": png_bytes.len()
    }))
}

fn run_cli_export(
    root: &std::path::Path,
    file: &std::path::Path,
    format: &str,
    out_opt: Option<&std::path::Path>,
    name_opt: Option<&str>,
    bom_format: &str,
) -> Result<serde_json::Value, String> {
    let (world, mod_reg) = load_world_headless(root, file)?;
    let stem = name_opt
        .map(|s| s.to_string())
        .or_else(|| {
            file.file_stem()
                .and_then(|s| s.to_str())
                .map(|s| s.to_string())
        })
        .unwrap_or_else(|| world.name.clone());

    let fmt = format.trim().to_ascii_lowercase();
    let (out_dir, explicit_file) = match out_opt {
        Some(p) if p.is_dir() => (p.to_path_buf(), None),
        Some(p) if p.extension().is_some() => (
            p.parent()
                .filter(|pr| !pr.as_os_str().is_empty())
                .map(|pr| pr.to_path_buf())
                .unwrap_or_else(|| root.join("exports")),
            Some(p.to_path_buf()),
        ),
        Some(p) => (p.to_path_buf(), None),
        None => (root.join("exports"), None),
    };
    std::fs::create_dir_all(&out_dir).map_err(|e| format!("Create export dir failed: {}", e))?;

    match fmt.as_str() {
        "blueprint-html" | "blueprint_html" | "blueprint" => {
            let mut res = ouranix::export_blueprint_html::export_blueprint_html(
                &world,
                &out_dir,
                Some(&stem),
                None,
            )?;
            if let Some(target) = explicit_file {
                let src = PathBuf::from(&res.path);
                if src != target {
                    if let Some(p) = target.parent()
                        && !p.as_os_str().is_empty()
                    {
                        std::fs::create_dir_all(p).ok();
                    }
                    std::fs::rename(&src, &target)
                        .or_else(|_| {
                            std::fs::copy(&src, &target).and_then(|_| std::fs::remove_file(&src))
                        })
                        .map_err(|e| {
                            format!(
                                "Move blueprint HTML to '{}' failed: {}",
                                target.display(),
                                e
                            )
                        })?;
                    res.path = target.to_string_lossy().into_owned();
                    res.filename = target
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or(&res.filename)
                        .to_string();
                }
            }
            Ok(serde_json::json!({ "ok": true, "format": "blueprint-html", "result": res }))
        }
        "glb" | "gltf" => {
            let mut res =
                ouranix::export_glb::export_glb(&world, &out_dir, &stem, None, true, None)?;
            if let Some(target) = explicit_file {
                let src = PathBuf::from(&res.path);
                if src != target {
                    if let Some(p) = target.parent()
                        && !p.as_os_str().is_empty()
                    {
                        std::fs::create_dir_all(p).ok();
                    }
                    std::fs::rename(&src, &target)
                        .or_else(|_| {
                            std::fs::copy(&src, &target).and_then(|_| std::fs::remove_file(&src))
                        })
                        .map_err(|e| format!("Move GLB to '{}' failed: {}", target.display(), e))?;
                    res.path = target.to_string_lossy().into_owned();
                    res.filename = target
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or(&res.filename)
                        .to_string();
                }
            }
            Ok(serde_json::json!({ "ok": true, "format": "glb", "result": res }))
        }
        "bom" | "bom-md" | "bom-csv" => {
            let eff_bom = if fmt == "bom-csv" {
                "csv"
            } else if fmt == "bom-md" {
                "md"
            } else {
                bom_format
            };
            let (mut out_path, mut filename, rep) =
                ouranix::export_glb::export_bom_file(&world, &out_dir, &stem, eff_bom, None)?;
            if let Some(target) = explicit_file {
                let src = PathBuf::from(&out_path);
                if src != target {
                    if let Some(p) = target.parent()
                        && !p.as_os_str().is_empty()
                    {
                        std::fs::create_dir_all(p).ok();
                    }
                    std::fs::rename(&src, &target)
                        .or_else(|_| {
                            std::fs::copy(&src, &target).and_then(|_| std::fs::remove_file(&src))
                        })
                        .map_err(|e| format!("Move BOM to '{}' failed: {}", target.display(), e))?;
                    out_path = target.to_string_lossy().into_owned();
                    filename = target
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or(&filename)
                        .to_string();
                }
            }
            let _ = &mod_reg;
            Ok(serde_json::json!({
                "ok": true,
                "format": "bom",
                "bom_format": eff_bom,
                "path": out_path,
                "filename": filename,
                "total_items": rep.total_items,
                "unique_materials": rep.unique_materials,
                "total_shulker_boxes": rep.total_shulker_boxes
            }))
        }
        _ => Err(format!(
            "Unsupported --format '{}'; expected blueprint-html | glb | bom",
            format
        )),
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
            "Cannot connect to Ouranix Pure-TCP transport at {}:{}: {}. Please start Ouranix first (start_ouranix.bat / ./start_ouranix.sh / ouranix serve).",
            host, port, e
        )
    })?;
    let _ = stream.set_nodelay(true);
    let (r, mut w) = stream.into_split();
    let mut r_lines = BufReader::new(r).lines();
    let mut stdout = tokio::io::stdout();

    if let Some(tok) = token {
        let auth_frame = serde_json::json!({ "op": "auth", "token": tok }).to_string();
        w.write_all(auth_frame.as_bytes())
            .await
            .map_err(|e| e.to_string())?;
        w.write_all(b"\n").await.map_err(|e| e.to_string())?;
        w.flush().await.map_err(|e| e.to_string())?;
        if let Ok(Some(resp)) = r_lines.next_line().await
            && !resp.contains("\"ok\":true")
        {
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
                        && !obj.contains_key("world")
                    {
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
            w.write_all(payload.as_bytes())
                .await
                .map_err(|e| e.to_string())?;
            w.write_all(b"\n").await.map_err(|e| e.to_string())?;
            w.flush().await.map_err(|e| e.to_string())?;
            if let Ok(Some(resp)) = r_lines.next_line().await {
                stdout
                    .write_all(resp.as_bytes())
                    .await
                    .map_err(|e| e.to_string())?;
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
                w.write_all(payload.as_bytes())
                    .await
                    .map_err(|e| e.to_string())?;
                w.write_all(b"\n").await.map_err(|e| e.to_string())?;
                w.flush().await.map_err(|e| e.to_string())?;
                if let Ok(Some(resp)) = r_lines.next_line().await {
                    stdout
                        .write_all(resp.as_bytes())
                        .await
                        .map_err(|e| e.to_string())?;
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
            w.write_all(payload.as_bytes())
                .await
                .map_err(|e| e.to_string())?;
            w.write_all(b"\n").await.map_err(|e| e.to_string())?;
            w.flush().await.map_err(|e| e.to_string())?;
            match r_lines.next_line().await {
                Ok(Some(resp)) => {
                    stdout
                        .write_all(resp.as_bytes())
                        .await
                        .map_err(|e| e.to_string())?;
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

async fn post_local_mcp(
    host: &str,
    port: u16,
    path: &str,
    body: &str,
    auth_token: Option<&str>,
) -> std::io::Result<String> {
    use tokio::io::AsyncReadExt;
    let mut stream = tokio::net::TcpStream::connect((host, port)).await?;
    let auth_hdr = auth_token
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(|t| format!("Authorization: Bearer {t}\r\n"))
        .unwrap_or_default();
    let req = format!(
        "POST {} HTTP/1.1\r\nHost: {}:{}\r\n{}Content-Type: application/json\r\nAccept: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        path,
        host,
        port,
        auth_hdr,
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
    let is_chunked = headers_str.lines().any(|l| {
        l.to_ascii_lowercase().starts_with("transfer-encoding:")
            && l.to_ascii_lowercase().contains("chunked")
    });
    let body_bytes = &raw[hdr_end + 4..];
    if is_chunked {
        Ok(String::from_utf8_lossy(&decode_http_chunked(body_bytes)).into_owned())
    } else {
        Ok(String::from_utf8_lossy(body_bytes).into_owned())
    }
}

#[cfg(test)]
mod main_tests {
    use super::{Cli, Commands, decode_http_chunked, resolve_bind_host};
    use clap::Parser;

    #[test]
    fn launcher_defaults_allow_explicit_scalar_overrides() {
        for (default_profile, profile) in [("full", "progressive"), ("progressive", "full")] {
            for overrides in [
                vec!["--port", "18760", "--tcp-port", "0", "--profile", profile],
                vec![
                    "--port=18760",
                    "--tcp-port=0",
                    if profile == "progressive" {
                        "--profile=progressive"
                    } else {
                        "--profile=full"
                    },
                ],
            ] {
                let mut args = vec![
                    "ouranix",
                    "serve",
                    "--port",
                    "7860",
                    "--tcp-port",
                    "7861",
                    "--profile",
                    default_profile,
                ];
                args.extend(overrides);
                let parsed =
                    Cli::try_parse_from(args).expect("explicit launcher options override defaults");
                match parsed.cmd {
                    Some(Commands::Serve {
                        port,
                        tcp_port,
                        profile: actual_profile,
                        ..
                    }) => {
                        assert_eq!(port, 18760);
                        assert_eq!(tcp_port, 0);
                        assert_eq!(actual_profile, profile);
                    }
                    _ => panic!("expected Serve subcommand"),
                }
            }
        }
        assert!(
            Cli::try_parse_from(["ouranix", "serve", "--port", "7860", "--port", "invalid"])
                .is_err()
        );
        assert!(
            Cli::try_parse_from([
                "ouranix",
                "serve",
                "--auth-token",
                "first",
                "--auth-token",
                "second"
            ])
            .is_err()
        );
    }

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
            Some(Commands::Serve {
                host,
                allow_remote,
                trusted_proxy,
                ..
            }) => {
                assert_eq!(host.as_deref(), Some("127.0.0.1"));
                assert!(allow_remote);
                assert!(trusted_proxy);
                assert_eq!(resolve_bind_host(host, allow_remote), "127.0.0.1");
            }
            _ => panic!("expected Serve subcommand"),
        }

        // Verify omitted --host with --allow-remote resolves to 0.0.0.0
        let parsed_default =
            Cli::try_parse_from(["ouranix", "serve", "--allow-remote"]).expect("clap parse");
        match parsed_default.cmd {
            Some(Commands::Serve {
                host,
                allow_remote,
                trusted_proxy,
                ..
            }) => {
                assert!(host.is_none());
                assert!(allow_remote);
                assert!(!trusted_proxy);
                assert_eq!(resolve_bind_host(host, allow_remote), "0.0.0.0");
            }
            _ => panic!("expected Serve subcommand"),
        }
    }

    #[test]
    fn test_headless_cli_audit_render_export_subcommands() {
        // 1. Verify Clap parsing for all three headless batch subcommands
        let p_audit = Cli::try_parse_from(["ouranix", "audit", "demo.ouranix", "--json"])
            .expect("audit parse");
        assert!(matches!(
            p_audit.cmd,
            Some(Commands::Audit { json: true, .. })
        ));

        let p_render = Cli::try_parse_from([
            "ouranix",
            "render",
            "demo.ouranix",
            "--out",
            "out.png",
            "--no-gpu",
        ])
        .expect("render parse");
        assert!(matches!(
            p_render.cmd,
            Some(Commands::Render { no_gpu: true, .. })
        ));

        let p_export = Cli::try_parse_from([
            "ouranix",
            "export",
            "demo.ouranix",
            "--format",
            "blueprint-html",
        ])
        .expect("export parse");
        assert!(matches!(p_export.cmd, Some(Commands::Export { .. })));

        let p_doctor =
            Cli::try_parse_from(["ouranix", "doctor", "--json", "--no-gpu"]).expect("doctor parse");
        assert!(matches!(
            p_doctor.cmd,
            Some(Commands::Doctor {
                json: true,
                no_gpu: true,
                ..
            })
        ));

        let p_diag = Cli::try_parse_from(["ouranix", "diag", "--out", "bundle.zip", "--json"])
            .expect("diag parse");
        assert!(matches!(
            p_diag.cmd,
            Some(Commands::Diag { json: true, .. })
        ));

        let p_replay = Cli::try_parse_from([
            "ouranix",
            "replay",
            "examples/jiangnan_pavilion.recipe.json",
            "--export",
            "ouranix,litematic",
            "--audit",
            "--strict",
        ])
        .expect("replay parse");
        assert!(matches!(
            p_replay.cmd,
            Some(Commands::Replay {
                audit: true,
                strict: true,
                ..
            })
        ));

        let p_safe = Cli::try_parse_from(["ouranix", "serve", "--safe-mode"]).expect("safe parse");
        assert!(matches!(
            p_safe.cmd,
            Some(Commands::Serve {
                safe_mode: true,
                ..
            })
        ));

        // 2. End-to-end headless run on a temporary .ouranix snapshot
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let tmp = std::env::temp_dir().join("ouranix_cli_batch_pipeline_test");
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();

        let mut w = ouranix::world::World::new(&root.join("assets"));
        w.name = "CliBatchDemo".to_string();
        let stone = w.palette.get_or_insert("stone_bricks");
        for x in 0..=4 {
            for z in 0..=4 {
                w.set_id(x, 64, z, stone);
            }
        }
        let lantern_id = w.palette.get_or_insert("lantern");
        w.set_id(2, 65, 2, lantern_id);
        let snap = tmp.join("demo.ouranix");
        std::fs::write(&snap, ouranix::projects::encode_world_ovz(&w).unwrap()).unwrap();

        let (audit_rep, _) = super::run_cli_audit(&root, &snap, "all", false).expect("cli audit");
        assert_eq!(audit_rep["ok"], true);
        assert_eq!(
            audit_rep["world_info"]["non_air_blocks"].as_u64().unwrap(),
            26
        );
        assert!(audit_rep["craft"].get("craft_score").is_none());
        assert!(audit_rep["craft"].get("craft_grade").is_none());
        assert!(audit_rep["craft"].get("structural_score").is_none());
        assert!(audit_rep["craft"]["defect_budget"]["summary"].is_string());

        let (audit_bench_rep, _) =
            super::run_cli_audit(&root, &snap, "all", true).expect("cli bench audit");
        assert!(audit_bench_rep["craft"]["structural_score"].is_number());
        assert!(audit_bench_rep["craft"].get("craft_grade").is_none());

        let png_out = tmp.join("render.png");
        let render_rep = super::run_cli_render(
            &root,
            &snap,
            &png_out,
            320,
            180,
            "front_right",
            "standard",
            "day",
            true,
        )
        .expect("cli render");
        assert_eq!(render_rep["ok"], true);
        assert_eq!(render_rep["renderer"], "cpu_fallback");
        assert!(png_out.is_file() && std::fs::metadata(&png_out).unwrap().len() > 200);

        let bp_out = tmp.join("manual.html");
        let bp_rep =
            super::run_cli_export(&root, &snap, "blueprint-html", Some(&bp_out), None, "md")
                .expect("cli bp");
        assert_eq!(bp_rep["ok"], true);
        assert!(bp_out.is_file());

        let glb_out = tmp.join("mesh.glb");
        let glb_rep = super::run_cli_export(&root, &snap, "glb", Some(&glb_out), None, "md")
            .expect("cli glb");
        assert_eq!(glb_rep["ok"], true);
        assert!(glb_out.is_file());

        let bom_out = tmp.join("bom.csv");
        let bom_rep = super::run_cli_export(&root, &snap, "bom", Some(&bom_out), None, "csv")
            .expect("cli bom");
        assert_eq!(bom_rep["ok"], true);
        assert!(bom_out.is_file());
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
