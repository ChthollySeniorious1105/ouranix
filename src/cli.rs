use clap::{Args, Parser, Subcommand};
use std::path::PathBuf;

#[derive(Parser)]
#[command(
    name = "ouranix",
    version,
    about = concat!("Ouranix v", env!("CARGO_PKG_VERSION"), " (AGPL-3.0) — Native Rust + wgpu Minecraft Java (1.20.1/1.21.1/1.21.11/26.3 + Litematica v7) 3D Studio, MCP Server (progressive default; full legacy/debug only), Pure-TCP Transport, and Offline Renderer")
)]
pub struct Cli {
    /// Runtime data root (or OURANIX_DATA_DIR); release builds default to the executable directory
    #[arg(long, global = true)]
    pub data_dir: Option<PathBuf>,
    /// Open Studio in browser after binding HTTP (default when launched without a subcommand; OURANIX_NO_BROWSER=1 suppresses browser launch)
    #[arg(long, global = true, conflicts_with = "no_browser")]
    pub open_browser: bool,
    /// Suppress automatic browser launch when running `ouranix` directly without a subcommand
    #[arg(long, global = true, conflicts_with = "open_browser")]
    pub no_browser: bool,
    #[command(flatten)]
    pub default_serve: ServeArgs,
    #[command(subcommand)]
    pub cmd: Option<Commands>,
}

#[derive(Args, Clone, Debug)]
pub struct ServeArgs {
    /// HTTP/Studio/MCP port (also honors OURANIX_PORT)
    #[arg(long, default_value_t = 7860, overrides_with = "port")]
    pub port: u16,
    /// Bind IP/host (defaults to `127.0.0.1` in local-only mode, or `0.0.0.0` when `--allow-remote` is set without `--host`; pass `--host 127.0.0.1 --allow-remote` to bind loopback-only behind a reverse proxy or SSH tunnel)
    #[arg(long)]
    pub host: Option<String>,
    /// Disable automatic hardware GPU compute offload and force pure CPU Rayon fallback
    #[arg(long, default_value_t = false)]
    pub no_gpu: bool,
    /// Default MCP tool profile: `progressive` (default ~16 KB / 15 tools + on-demand `ouranix_discover_tools`) or `full` (legacy/debug only: complete 51-tool upfront manifest). (`weak` is retired -> 410 Gone.)
    #[arg(long, default_value = "progressive", overrides_with = "profile")]
    pub profile: String,
    /// Native Pure-TCP NDJSON server port (0 disables; script/eval transport). Zero MCP overhead; shares live Ouranix Studio 3D state.
    #[arg(long, default_value_t = 7861, overrides_with = "tcp_port")]
    pub tcp_port: u16,
    /// Explicitly allow non-local (LAN/WAN) access: relaxes Host/Origin local-only guard and defaults `--host` to `0.0.0.0` if omitted (explicit `--host 127.0.0.1` stays loopback-only). Combine with `--auth-token` for protected remote access.
    #[arg(long, default_value_t = false)]
    pub allow_remote: bool,
    /// Trust the rightmost proxy-appended `X-Forwarded-For` IP (only from loopback/private proxy peers) for HTTP rate-limiting and audit attribution. Default false: always key strictly on socket peer IP.
    #[arg(long, default_value_t = false)]
    pub trusted_proxy: bool,
    /// Optional bearer/header secret token (`OURANIX_AUTH_TOKEN` env also supported) required on `/mcp`, `/sse`, `/api/*`, `/ws` and Pure-TCP `:7861`.
    #[arg(long)]
    pub auth_token: Option<String>,
    /// Optional path to a local official Minecraft client `.jar` (also supports `OURANIX_MC_JAR` env) for client-side vanilla texture extraction.
    #[arg(long)]
    pub mc_jar: Option<PathBuf>,
    /// Override embedded frontend with an external web directory (or OURANIX_WEB_DIR)
    #[arg(long)]
    pub web_dir: Option<PathBuf>,
    /// Maximum number of worlds kept resident in RAM (`0` = unlimited). Excess idle worlds auto-offload to disk via LRU.
    #[arg(long, default_value_t = 8)]
    pub max_resident_worlds: usize,
    /// Per-world maximum Undo stack depth (`1..=256`, default `32`).
    #[arg(long, default_value_t = 32)]
    pub max_undo_depth: usize,
    /// Safe Mode: skips third-party mods/resource packs, forces CPU Rayon fallback, suppresses crash auto-recovery, and isolates any corrupted world files so the server always boots cleanly.
    #[arg(long, default_value_t = false)]
    pub safe_mode: bool,
}

#[derive(Subcommand)]
pub enum Commands {
    /// Check upstream Releases and install a newer executable after confirmation
    Update,
    /// Run live Ouranix multi-workflow Rust engine + Hardware GPU Offload + Ouranix Studio 3D viewport + MCP HTTP (/mcp)
    Serve(ServeArgs),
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
        /// Optional: after connecting, run a <=60s zero-GPU / zero-client-JAR starter house build to verify the pipeline end-to-end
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
