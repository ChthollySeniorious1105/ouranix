// Copyright (c) 2026 Ouranix Contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Interactive `ouranix connect` CLI wizard for one-command MCP & Agent Skills setup.
//!
//! Supports direct global configuration for:
//! 1. Codex (`~/.codex/config.toml` + `~/.codex/skills/`)
//! 2. Claude Code (`~/.claude.json` + `~/.claude/skills/`)
//! 3. OpenCode (`~/.config/opencode/opencode.json` + `~/.config/opencode/skills/`)
//! 4. Antigravity (Gemini) (`~/.gemini/config/mcp_config.json` + `~/.gemini/config/skills/`)
//! 5. Pi (`~/.pi/agent/mcp.json` + `~/.pi/agent/skills/`)
//! 6. Oh My Pi / `omp.sh` (`~/.omp/agent/mcp.json` + `~/.omp/agent/skills/`)
//! 7. Connect Later (retains universal custom-client connection guide)

use serde_json::{Map, Value, json};
use std::fs;
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};

const FLAGSHIP_ARCHITECT_SKILLS: &[&str] = &[
    "ouranix_architect_survival",
    "ouranix_architect_color",
    "ouranix_architect_complex",
];

const SHARED_REF_FILES: &[&str] = &[
    "depth-and-anti-flatness.md",
    "ouranix-mcp-playbook.md",
    "reference-vision-protocol.md",
    "spectacle-and-signature-craft.md",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentTarget {
    Codex,
    ClaudeCode,
    OpenCode,
    Antigravity,
    Pi,
    OhMyPi,
    ConnectLater,
}

impl AgentTarget {
    pub fn display_name(self) -> &'static str {
        match self {
            Self::Codex => "Codex",
            Self::ClaudeCode => "Claude Code",
            Self::OpenCode => "OpenCode",
            Self::Antigravity => "Antigravity(Gemini)",
            Self::Pi => "Pi",
            Self::OhMyPi => "Oh My Pi (omp.sh)",
            Self::ConnectLater => "Connect Later",
        }
    }

    pub fn parse_selection(raw: &str) -> Option<Self> {
        let s = raw.trim().to_ascii_lowercase();
        if s.is_empty() {
            return None;
        }
        match s.as_str() {
            "1" | "codex" | "openai-codex" | "openai codex" => Some(Self::Codex),
            "2" | "claude" | "claude code" | "claude-code" | "claudecode" => Some(Self::ClaudeCode),
            "3" | "opencode" | "open code" | "open-code" => Some(Self::OpenCode),
            "4"
            | "antigravity"
            | "antigravity(gemini)"
            | "antigravity (gemini)"
            | "gemini"
            | "agy" => Some(Self::Antigravity),
            "5" | "pi" | "pi-agent" | "pi agent" => Some(Self::Pi),
            "6" | "omp" | "omp.sh" | "oh-my-pi" | "oh my pi" | "ohmypi" => Some(Self::OhMyPi),
            "7" | "later" | "connect later" | "connect-later" | "skip" | "cancel" | "quit"
            | "q" => Some(Self::ConnectLater),
            _ => None,
        }
    }

    pub fn mcp_config_path(self, home: &Path) -> Option<PathBuf> {
        match self {
            Self::Codex => Some(home.join(".codex").join("config.toml")),
            Self::ClaudeCode => Some(home.join(".claude.json")),
            Self::OpenCode => Some(home.join(".config").join("opencode").join("opencode.json")),
            Self::Antigravity => Some(home.join(".gemini").join("config").join("mcp_config.json")),
            Self::Pi => Some(home.join(".pi").join("agent").join("mcp.json")),
            Self::OhMyPi => Some(home.join(".omp").join("agent").join("mcp.json")),
            Self::ConnectLater => None,
        }
    }

    pub fn skills_dir(self, home: &Path) -> Option<PathBuf> {
        match self {
            Self::Codex => Some(home.join(".codex").join("skills")),
            Self::ClaudeCode => Some(home.join(".claude").join("skills")),
            Self::OpenCode => Some(home.join(".config").join("opencode").join("skills")),
            Self::Antigravity => Some(home.join(".gemini").join("config").join("skills")),
            Self::Pi => Some(home.join(".pi").join("agent").join("skills")),
            Self::OhMyPi => Some(home.join(".omp").join("agent").join("skills")),
            Self::ConnectLater => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ConnectOptions {
    pub version: String,
    pub host: String,
    pub port: u16,
    pub world: Option<String>,
    pub auth_token: Option<String>,
    pub auth_token_source: Option<String>,
    pub preset_agent: Option<String>,
    pub preset_install_skills: Option<bool>,
    pub data_root: PathBuf,
    pub dry_run: bool,
    /// When true, runs a <=60s zero-GPU zero-client-JAR starter house smoke build after connecting.
    pub smoke: bool,
}

impl ConnectOptions {
    pub fn mcp_url(&self) -> String {
        let qs = self
            .world
            .as_deref()
            .map(str::trim)
            .filter(|w| !w.is_empty())
            .map(|w| format!("?world={w}"))
            .unwrap_or_default();
        format!("http://{}:{}/mcp{}", self.host, self.port, qs)
    }

    pub fn sse_url(&self) -> String {
        let qs = self
            .world
            .as_deref()
            .map(str::trim)
            .filter(|w| !w.is_empty())
            .map(|w| format!("?world={w}"))
            .unwrap_or_default();
        format!("http://{}:{}/sse{}", self.host, self.port, qs)
    }
}

pub fn user_home_dir() -> Option<PathBuf> {
    if let Ok(h) = std::env::var("HOME")
        && !h.trim().is_empty()
    {
        return Some(PathBuf::from(h));
    }
    if let Ok(h) = std::env::var("USERPROFILE")
        && !h.trim().is_empty()
    {
        return Some(PathBuf::from(h));
    }
    None
}

/// Locate the Ouranix skills source directory (checks data root, executable dir, and CWD).
pub fn find_skills_source_dir(data_root: &Path) -> Option<PathBuf> {
    let mut roots: Vec<PathBuf> = vec![data_root.to_path_buf()];
    if let Ok(exe) = std::env::current_exe()
        && let Some(parent) = exe.parent()
    {
        roots.push(parent.to_path_buf());
    }
    if let Ok(cwd) = std::env::current_dir() {
        roots.push(cwd);
    }
    for root in roots {
        let dir = root.join("skills");
        if dir.is_dir() && !discover_skills(&dir).is_empty() {
            return Some(dir);
        }
    }
    None
}

pub fn discover_skills(skills_dir: &Path) -> Vec<PathBuf> {
    let Ok(rd) = fs::read_dir(skills_dir) else {
        return Vec::new();
    };
    let mut dirs: Vec<PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_dir()
                && !p
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("_")
                    .starts_with('_')
                && p.join("SKILL.md").is_file()
        })
        .collect();
    dirs.sort();
    dirs
}

/// Upsert `[mcp_servers.ouranix]` inside a Codex TOML config file without clobbering other tables.
pub fn upsert_codex_toml(existing: &str, url: &str, auth_token: Option<&str>) -> String {
    let mut section = format!(
        "[mcp_servers.ouranix]\nurl = \"{}\"\n",
        escape_toml_str(url)
    );
    if let Some(tok) = auth_token.map(str::trim).filter(|t| !t.is_empty()) {
        section.push_str(&format!(
            "http_headers = {{ Authorization = \"Bearer {}\" }}\n",
            escape_toml_str(tok)
        ));
    }

    let lines: Vec<&str> = existing.lines().collect();
    let mut out: Vec<String> = Vec::new();
    let mut i = 0usize;
    let mut replaced = false;

    while i < lines.len() {
        let trimmed = lines[i].trim();
        if trimmed == "[mcp_servers.ouranix]" {
            replaced = true;
            // Skip all lines until next TOML table header (`[...]`)
            i += 1;
            while i < lines.len() {
                let t = lines[i].trim();
                if t.starts_with('[') && t.ends_with(']') {
                    break;
                }
                i += 1;
            }
            if !out.is_empty() && !out.last().is_some_and(|l| l.trim().is_empty()) {
                out.push(String::new());
            }
            out.push(section.trim_end().to_string());
            if i < lines.len() {
                out.push(String::new());
            }
            continue;
        }
        out.push(lines[i].to_string());
        i += 1;
    }

    if !replaced {
        if !out.is_empty() && !out.last().is_some_and(|l| l.trim().is_empty()) {
            out.push(String::new());
        }
        out.push(section.trim_end().to_string());
    }

    let mut joined = out.join("\n");
    if !joined.ends_with('\n') {
        joined.push('\n');
    }
    joined
}

fn escape_toml_str(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

/// Merge Ouranix MCP entry into an agent's JSON config, preserving all other keys & servers.
pub fn merge_agent_mcp_json(
    target: AgentTarget,
    existing_json: Option<&str>,
    url: &str,
    auth_token: Option<&str>,
) -> Result<String, String> {
    let mut root_val: Value = match existing_json.map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw) => serde_json::from_str(raw)
            .map_err(|e| format!("Existing config is not valid JSON: {e}"))?,
        None => Value::Object(Map::new()),
    };
    let root_obj = root_val
        .as_object_mut()
        .ok_or_else(|| "Existing config root must be a JSON object".to_string())?;

    let token_clean = auth_token.map(str::trim).filter(|t| !t.is_empty());
    let headers_val = token_clean.map(|tok| json!({ "Authorization": format!("Bearer {tok}") }));

    match target {
        AgentTarget::ClaudeCode | AgentTarget::OhMyPi => {
            let entry = if let Some(h) = headers_val {
                json!({ "type": "http", "url": url, "headers": h })
            } else {
                json!({ "type": "http", "url": url })
            };
            upsert_nested_object_entry(root_obj, "mcpServers", "ouranix", entry)?;
        }
        AgentTarget::OpenCode => {
            let entry = if let Some(h) = headers_val {
                json!({ "type": "remote", "url": url, "headers": h })
            } else {
                json!({ "type": "remote", "url": url })
            };
            upsert_nested_object_entry(root_obj, "mcp", "ouranix", entry)?;
        }
        AgentTarget::Antigravity | AgentTarget::Pi => {
            let entry = if let Some(h) = headers_val {
                json!({ "url": url, "headers": h })
            } else {
                json!({ "url": url })
            };
            upsert_nested_object_entry(root_obj, "mcpServers", "ouranix", entry)?;
        }
        AgentTarget::Codex | AgentTarget::ConnectLater => {
            return Err(format!(
                "{} does not use JSON MCP config",
                target.display_name()
            ));
        }
    }

    let mut rendered = serde_json::to_string_pretty(&root_val)
        .map_err(|e| format!("Failed to serialize JSON config: {e}"))?;
    rendered.push('\n');
    Ok(rendered)
}

fn upsert_nested_object_entry(
    root: &mut Map<String, Value>,
    parent_key: &str,
    child_key: &str,
    value: Value,
) -> Result<(), String> {
    let parent = root
        .entry(parent_key.to_string())
        .or_insert_with(|| Value::Object(Map::new()));
    let parent_obj = parent
        .as_object_mut()
        .ok_or_else(|| format!("Existing `{parent_key}` key is not a JSON object"))?;
    parent_obj.insert(child_key.to_string(), value);
    Ok(())
}

/// Write/merge the global MCP configuration for `target` under `home`.
pub fn install_agent_mcp(
    target: AgentTarget,
    home: &Path,
    url: &str,
    auth_token: Option<&str>,
    dry_run: bool,
) -> Result<PathBuf, String> {
    let cfg_path = target
        .mcp_config_path(home)
        .ok_or_else(|| "No config path for Connect Later".to_string())?;
    let existing = if cfg_path.is_file() {
        Some(
            fs::read_to_string(&cfg_path)
                .map_err(|e| format!("Failed to read {}: {}", cfg_path.display(), e))?,
        )
    } else {
        None
    };

    let updated = match target {
        AgentTarget::Codex => upsert_codex_toml(existing.as_deref().unwrap_or(""), url, auth_token),
        _ => merge_agent_mcp_json(target, existing.as_deref(), url, auth_token)?,
    };

    if !dry_run {
        if let Some(parent) = cfg_path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create {}: {}", parent.display(), e))?;
        }
        if cfg_path.is_file() {
            let bak = cfg_path.with_extension(format!(
                "{}.bak",
                cfg_path
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("cfg")
            ));
            let _ = fs::copy(&cfg_path, bak);
        }
        fs::write(&cfg_path, updated)
            .map_err(|e| format!("Failed to write {}: {}", cfg_path.display(), e))?;
    }
    Ok(cfg_path)
}

/// Install self-contained Ouranix skills from `skills_source_dir` into `dest_skills_dir`.
/// Handles BOTH pre-assembled portable release `skills/` and raw source-repo `skills/`
/// (auto-injecting `scripts/ouranix_canvas.py`, `ovox_studio.py`, `ouranix_tcp.py`, and `_shared/*.md`).
pub fn install_self_contained_skills(
    skills_source_dir: &Path,
    dest_skills_dir: &Path,
    dry_run: bool,
) -> Result<Vec<String>, String> {
    let skill_dirs = discover_skills(skills_source_dir);
    if skill_dirs.is_empty() {
        return Err(format!(
            "No valid skill directories (containing SKILL.md) found in {}",
            skills_source_dir.display()
        ));
    }
    let repo_root = skills_source_dir.parent();
    let scripts_dir = repo_root.map(|r| r.join("scripts"));
    let shared_dir = skills_source_dir.join("_shared");

    if !dry_run {
        fs::create_dir_all(dest_skills_dir)
            .map_err(|e| format!("Failed to create {}: {}", dest_skills_dir.display(), e))?;
    }

    let mut installed_names = Vec::new();
    for src_skill in skill_dirs {
        let Some(name) = src_skill.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let dst_skill = dest_skills_dir.join(name);
        if !dry_run {
            if dst_skill.exists() {
                fs::remove_dir_all(&dst_skill)
                    .map_err(|e| format!("Failed to replace {}: {}", dst_skill.display(), e))?;
            }
            copy_dir_recursive(&src_skill, &dst_skill)?;

            // Inject canonical shared helper scripts when installing from a source checkout
            if let Some(ref sdir) = scripts_dir {
                if name == "ouranix_weak" {
                    let tcp_src = sdir.join("ouranix_tcp.py");
                    let tcp_dst = dst_skill.join("ouranix_tcp.py");
                    if tcp_src.is_file() && !tcp_dst.is_file() {
                        fs::copy(&tcp_src, &tcp_dst)
                            .map_err(|e| format!("Failed to copy ouranix_tcp.py: {e}"))?;
                    }
                } else if name != "ouranix_minimal" {
                    for helper in ["ouranix_canvas.py", "ovox_studio.py"] {
                        let h_src = sdir.join(helper);
                        let h_dst = dst_skill.join("scripts").join(helper);
                        if h_src.is_file() && !h_dst.is_file() {
                            fs::create_dir_all(dst_skill.join("scripts"))
                                .map_err(|e| format!("Failed to create scripts dir: {e}"))?;
                            fs::copy(&h_src, &h_dst)
                                .map_err(|e| format!("Failed to copy {helper}: {e}"))?;
                        }
                    }
                }
            }
            if FLAGSHIP_ARCHITECT_SKILLS.contains(&name) && shared_dir.is_dir() {
                let ref_dst_dir = dst_skill.join("references");
                for shared_ref in SHARED_REF_FILES {
                    let r_src = shared_dir.join(shared_ref);
                    let r_dst = ref_dst_dir.join(shared_ref);
                    if r_src.is_file() && !r_dst.is_file() {
                        fs::create_dir_all(&ref_dst_dir)
                            .map_err(|e| format!("Failed to create references dir: {e}"))?;
                        fs::copy(&r_src, &r_dst)
                            .map_err(|e| format!("Failed to copy {shared_ref}: {e}"))?;
                    }
                }
            }
        }
        installed_names.push(name.to_string());
    }
    Ok(installed_names)
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), String> {
    fs::create_dir_all(dst).map_err(|e| format!("Failed to create {}: {e}", dst.display()))?;
    let rd = fs::read_dir(src).map_err(|e| format!("Failed to read {}: {e}", src.display()))?;
    for entry in rd.flatten() {
        let p = entry.path();
        let fname = entry.file_name();
        let fname_s = fname.to_string_lossy();
        if fname_s == "__pycache__" || fname_s.ends_with(".pyc") || fname_s.ends_with(".pyo") {
            continue;
        }
        let target = dst.join(&fname);
        if p.is_dir() {
            copy_dir_recursive(&p, &target)?;
        } else if p.is_file() {
            fs::copy(&p, &target).map_err(|e| {
                format!(
                    "Failed to copy {} -> {}: {e}",
                    p.display(),
                    target.display()
                )
            })?;
        }
    }
    Ok(())
}

fn parse_yes_no(raw: &str) -> Option<bool> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "y" | "yes" | "1" | "true" => Some(true),
        "n" | "no" | "0" | "false" => Some(false),
        _ => None,
    }
}

fn print_custom_client_note(out: &mut impl Write, opts: &ConnectOptions) {
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "Using another MCP client (Cursor, Windsurf, Cline, VS Code, Cherry Studio, Zed, Continue, or custom)?"
    );
    let _ = writeln!(out, "  Streamable HTTP : {}", opts.mcp_url());
    let _ = writeln!(out, "  Legacy SSE      : {}", opts.sse_url());
    let _ = writeln!(
        out,
        "  Stdio Bridge    : ouranix mcp-stdio --port {}",
        opts.port
    );
    let _ = writeln!(
        out,
        "  More snippets   : run `ouranix setup <client>` or see `configs/` & `docs/MANUAL.md`."
    );
}

/// Execute interactive (or flag-driven) `ouranix connect` workflow with pluggable stdio for tests.
pub fn run_connect_interactive<R: BufRead, W: Write>(
    opts: &ConnectOptions,
    home: &Path,
    reader: &mut R,
    out: &mut W,
) -> Result<(), String> {
    let _ = writeln!(out, "Welcome to Ouranix v{}!", opts.version);
    if let Some(ref src) = opts.auth_token_source {
        let _ = writeln!(
            out,
            "(Auth token detected from {src}; Bearer Authorization header will be included.)"
        );
    }

    let chosen = if let Some(ref preset) = opts.preset_agent {
        AgentTarget::parse_selection(preset).ok_or_else(|| {
            format!(
                "Unrecognized agent `{preset}`. Valid options: codex, claude, opencode, antigravity, pi, omp, later"
            )
        })?
    } else {
        let _ = writeln!(out, "Pick an agent you want to connect with:");
        let _ = writeln!(out, "1. Codex");
        let _ = writeln!(out, "2. Claude Code");
        let _ = writeln!(out, "3. OpenCode");
        let _ = writeln!(out, "4. Antigravity(Gemini)");
        let _ = writeln!(out, "5. Pi");
        let _ = writeln!(out, "6. Oh My Pi (omp.sh)");
        let _ = writeln!(out, "7. Connect Later");
        let _ = writeln!(out);

        loop {
            let _ = write!(out, "Type a number or a name above: ");
            let _ = out.flush();
            let mut line = String::new();
            let n = reader
                .read_line(&mut line)
                .map_err(|e| format!("Failed to read input: {e}"))?;
            if n == 0 {
                let _ = writeln!(out, "\nCancelled.");
                return Ok(());
            }
            if let Some(target) = AgentTarget::parse_selection(&line) {
                break target;
            }
            let _ = writeln!(
                out,
                "Invalid selection `{}`. Please enter 1-7 or an agent name (e.g. codex, claude, opencode, antigravity, pi, omp, later).",
                line.trim()
            );
        }
    };

    if chosen == AgentTarget::ConnectLater {
        let _ = writeln!(
            out,
            "\nSkipped automatic agent connection. You can run `ouranix connect` anytime."
        );
        if opts.smoke && !opts.dry_run {
            run_connect_smoke_nonfatal(opts, out);
        }
        print_custom_client_note(out, opts);
        return Ok(());
    }

    let url = opts.mcp_url();
    let cfg_path = install_agent_mcp(chosen, home, &url, opts.auth_token.as_deref(), opts.dry_run)?;

    let _ = writeln!(out);
    if opts.dry_run {
        let _ = writeln!(
            out,
            "[DRY-RUN] Would configure {} global MCP at: {}",
            chosen.display_name(),
            cfg_path.display()
        );
    } else {
        let _ = writeln!(
            out,
            "[OK] Connected Ouranix MCP ({}) for {} -> {}",
            url,
            chosen.display_name(),
            cfg_path.display()
        );
    }
    if chosen == AgentTarget::Pi {
        let _ = writeln!(
            out,
            "  Tip for Pi: ensure `pi-mcp-adapter` is installed (`pi install npm:pi-mcp-adapter`)."
        );
    }
    if chosen == AgentTarget::OhMyPi {
        let _ = writeln!(
            out,
            "  Tip for Oh My Pi (omp.sh): HTTP MCP is natively supported; use `/mcp` inside omp or `.omp/mcp.json` for project-local overrides."
        );
    }
    if chosen == AgentTarget::Antigravity {
        let _ = writeln!(
            out,
            "  Tip: If you also use Gemini CLI, run `ouranix setup gemini` for `~/.gemini/settings.json`."
        );
    }

    // Step 2: Optional Ouranix-skills installation
    let Some(skills_src) = find_skills_source_dir(&opts.data_root) else {
        let _ = writeln!(
            out,
            "\nNote: No local `skills/` folder found next to Ouranix; skipped skill installation."
        );
        let _ = writeln!(
            out,
            "You can download `Ouranix-v{}-Skills-All.zip` from GitHub Releases and extract into {}.",
            opts.version,
            chosen
                .skills_dir(home)
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| "your agent's skills/ directory".to_string())
        );
        if opts.smoke && !opts.dry_run {
            run_connect_smoke_nonfatal(opts, out);
        }
        print_custom_client_note(out, opts);
        return Ok(());
    };

    let skill_dirs = discover_skills(&skills_src);
    let skill_names: Vec<String> = skill_dirs
        .iter()
        .filter_map(|p| p.file_name().and_then(|n| n.to_str()).map(String::from))
        .collect();
    let dest_skills_dir = chosen
        .skills_dir(home)
        .ok_or_else(|| "Missing skills destination dir".to_string())?;

    let _ = writeln!(out);
    let _ = writeln!(out, "Install Ouranix-skills ?");
    let _ = writeln!(
        out,
        "The following skills ({}) will be installed to your agent ({}):",
        skill_names.len(),
        dest_skills_dir.display()
    );
    for name in &skill_names {
        let _ = writeln!(out, "  {name}");
    }
    let _ = writeln!(out);

    let confirm_skills = if let Some(preset) = opts.preset_install_skills {
        preset
    } else {
        loop {
            let _ = write!(out, "Install the skills [Y]es/[N]o? : ");
            let _ = out.flush();
            let mut line = String::new();
            let n = reader
                .read_line(&mut line)
                .map_err(|e| format!("Failed to read input: {e}"))?;
            if n == 0 {
                break false;
            }
            if let Some(ans) = parse_yes_no(&line) {
                break ans;
            }
            let _ = writeln!(out, "Please type Y (Yes) or N (No).");
        }
    };

    if confirm_skills {
        let installed = install_self_contained_skills(&skills_src, &dest_skills_dir, opts.dry_run)?;
        if opts.dry_run {
            let _ = writeln!(
                out,
                "[DRY-RUN] Would install {} Ouranix skills into {}",
                installed.len(),
                dest_skills_dir.display()
            );
        } else {
            let _ = writeln!(
                out,
                "[OK] Installed {} Ouranix skills into {}!",
                installed.len(),
                dest_skills_dir.display()
            );
            let _ = writeln!(
                out,
                "Restart {} (or reload MCP/skills) to start building with Ouranix.",
                chosen.display_name()
            );
        }
    } else {
        let _ = writeln!(
            out,
            "Cancelled skills installation. Your {} MCP connection remains active.",
            chosen.display_name()
        );
        let _ = writeln!(
            out,
            "You can install skills anytime later by running `ouranix connect` again."
        );
    }

    if opts.smoke && !opts.dry_run {
        run_connect_smoke_nonfatal(opts, out);
    }

    print_custom_client_note(out, opts);
    Ok(())
}

#[derive(Debug, Clone)]
pub struct SmokeBuildSummary {
    pub elapsed_ms: u64,
    pub non_air_blocks: usize,
    pub parts_count: usize,
    pub blocking_defects: usize,
    pub project_path: PathBuf,
    pub litematic_path: PathBuf,
    pub preview_png_path: PathBuf,
}

/// Zero-GPU, zero-client-JAR starter house smoke build (`ouranix connect --smoke`).
/// Builds, audits (asserting 0 blocking defects), saves `.ouranix`, exports `.litematic`, and renders a CPU preview PNG.
pub fn run_connect_smoke_build(
    data_root: &Path,
    host: &str,
    port: u16,
    out: &mut impl Write,
) -> Result<SmokeBuildSummary, String> {
    let t0 = std::time::Instant::now();
    let assets_dir = data_root.join("assets");
    let projects_dir = data_root.join("projects");
    let exports_dir = data_root.join("exports");
    fs::create_dir_all(&projects_dir).map_err(|e| {
        format!(
            "Cannot create projects dir '{}': {e}. Fix: pass `--data-dir <writable-dir>`.",
            projects_dir.display()
        )
    })?;
    fs::create_dir_all(&exports_dir).map_err(|e| {
        format!(
            "Cannot create exports dir '{}': {e}. Fix: pass `--data-dir <writable-dir>`.",
            exports_dir.display()
        )
    })?;

    let mut world = crate::world::World::new_with_auto_mc_jar(&assets_dir, false);
    world.name = "starter_first_house".to_string();
    let req = crate::wizard_gen::WizardGenerateReq {
        style: "timber_manor".to_string(),
        size: "small".to_string(),
        floors: 2,
        include_interior: true,
        include_garden: true,
        world_id: Some("starter_first_house".to_string()),
        create_new_world: false,
        seed: 2026,
    };
    let (_, report) = crate::wizard_gen::generate_wizard_building(&mut world, &req)?;
    if report.blocking_defects > 0 {
        return Err(format!(
            "Smoke build audit reported {} blocking defect(s): {}",
            report.blocking_defects, report.defect_budget_summary
        ));
    }

    let project_path = projects_dir.join("starter_first_house.ouranix");
    let ovz = crate::projects::encode_world_ovz(&world)?;
    crate::projects::write_file_atomic(&project_path, &ovz, false)?;

    let lit_res = crate::export_mca::export_litematic_with_version(
        &world,
        None,
        &exports_dir,
        Some("starter_first_house"),
        None,
        None,
    )?;
    let litematic_path = PathBuf::from(&lit_res.path);

    let preview_png_path = exports_dir.join("starter_first_house.png");
    let bounds = world
        .occupied_bounds()
        .unwrap_or([-16, 60, -16, 16, 84, 16]);
    let (cam, look_at, fov_deg, max_dist) =
        crate::raycast::camera_for_named_view(bounds, "front_right", "+z", false, 45.0, 16.0 / 9.0);
    let view = crate::raycast::CameraView {
        cam,
        look_at,
        fov_deg,
        width: 640,
        height: 360,
        max_dist,
        time_of_day: "day",
        clip_y: None,
    };
    let rendered = crate::raycast::render_camera_png_ex(
        &world,
        &view,
        &crate::gpu::RenderSettings::standard(),
        None,
    );
    crate::projects::write_file_atomic(&preview_png_path, &rendered, false)?;

    let elapsed_ms = t0.elapsed().as_millis() as u64;
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "[SMOKE OK] Built your first house in {:.2}s ({} blocks, {} named parts, 0 blocking defects)!",
        elapsed_ms as f64 / 1000.0,
        report.non_air_blocks,
        report.parts_count,
    );
    let _ = writeln!(out, "  Project   : {}", project_path.display());
    let _ = writeln!(out, "  Schematic : {}", litematic_path.display());
    let _ = writeln!(out, "  Preview   : {}", preview_png_path.display());
    let _ = writeln!(
        out,
        "  Next step : run `ouranix serve` and open http://{}:{}/?world=starter_first_house",
        host, port
    );

    Ok(SmokeBuildSummary {
        elapsed_ms,
        non_air_blocks: report.non_air_blocks,
        parts_count: report.parts_count,
        blocking_defects: report.blocking_defects,
        project_path,
        litematic_path,
        preview_png_path,
    })
}

fn run_connect_smoke_nonfatal(opts: &ConnectOptions, out: &mut impl Write) {
    if let Err(err) = run_connect_smoke_build(&opts.data_root, &opts.host, opts.port, out) {
        let _ = writeln!(
            out,
            "\n[SMOKE WARN] Starter smoke build did not complete (your Agent MCP connection is still installed): {err}"
        );
        let _ = writeln!(
            out,
            "  Fix Hint: verify `--data-dir` is writable (`ouranix doctor`) and retry `ouranix connect --smoke`."
        );
    }
}

pub fn run_connect_cli(opts: &ConnectOptions) -> Result<(), String> {
    let home = user_home_dir().ok_or_else(|| {
        "Cannot determine user home directory (HOME / USERPROFILE not set)".to_string()
    })?;
    let stdin = io::stdin();
    let mut reader = stdin.lock();
    let stdout = io::stdout();
    let mut writer = stdout.lock();
    run_connect_interactive(opts, &home, &mut reader, &mut writer)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_agent_selection_parser() {
        assert_eq!(AgentTarget::parse_selection("1"), Some(AgentTarget::Codex));
        assert_eq!(
            AgentTarget::parse_selection("Codex"),
            Some(AgentTarget::Codex)
        );
        assert_eq!(
            AgentTarget::parse_selection("2"),
            Some(AgentTarget::ClaudeCode)
        );
        assert_eq!(
            AgentTarget::parse_selection("claude code"),
            Some(AgentTarget::ClaudeCode)
        );
        assert_eq!(
            AgentTarget::parse_selection("3"),
            Some(AgentTarget::OpenCode)
        );
        assert_eq!(
            AgentTarget::parse_selection("4"),
            Some(AgentTarget::Antigravity)
        );
        assert_eq!(
            AgentTarget::parse_selection("gemini"),
            Some(AgentTarget::Antigravity)
        );
        assert_eq!(AgentTarget::parse_selection("5"), Some(AgentTarget::Pi));
        assert_eq!(AgentTarget::parse_selection("6"), Some(AgentTarget::OhMyPi));
        assert_eq!(
            AgentTarget::parse_selection("omp"),
            Some(AgentTarget::OhMyPi)
        );
        assert_eq!(
            AgentTarget::parse_selection("omp.sh"),
            Some(AgentTarget::OhMyPi)
        );
        assert_eq!(
            AgentTarget::parse_selection("oh-my-pi"),
            Some(AgentTarget::OhMyPi)
        );
        assert_eq!(
            AgentTarget::parse_selection("7"),
            Some(AgentTarget::ConnectLater)
        );
        assert_eq!(
            AgentTarget::parse_selection("connect later"),
            Some(AgentTarget::ConnectLater)
        );
        assert_eq!(AgentTarget::parse_selection("unknown"), None);
    }

    #[test]
    fn test_upsert_codex_toml_preserves_other_tables() {
        let existing = "model = \"gpt-5\"\n\n[mcp_servers.other]\nurl = \"http://localhost:9000\"\n\n[mcp_servers.ouranix]\nurl = \"http://127.0.0.1:7000/mcp\"\n\n[analytics]\nenabled = false\n";
        let updated = upsert_codex_toml(existing, "http://127.0.0.1:7860/mcp", Some("tok-abc"));
        assert!(updated.contains("model = \"gpt-5\""));
        assert!(updated.contains("[mcp_servers.other]\nurl = \"http://localhost:9000\""));
        assert!(updated.contains("[mcp_servers.ouranix]\nurl = \"http://127.0.0.1:7860/mcp\"\nhttp_headers = { Authorization = \"Bearer tok-abc\" }"));
        assert!(updated.contains("[analytics]\nenabled = false"));
        assert!(!updated.contains("7000"));
    }

    #[test]
    fn test_merge_json_preserves_existing_servers() {
        let existing = r#"{"theme":"dark","mcpServers":{"github":{"url":"https://example.com"}}}"#;
        let out = merge_agent_mcp_json(
            AgentTarget::ClaudeCode,
            Some(existing),
            "http://127.0.0.1:7860/mcp",
            Some("sec123"),
        )
        .unwrap();
        let v: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(v["theme"], "dark");
        assert_eq!(v["mcpServers"]["github"]["url"], "https://example.com");
        assert_eq!(v["mcpServers"]["ouranix"]["type"], "http");
        assert_eq!(
            v["mcpServers"]["ouranix"]["url"],
            "http://127.0.0.1:7860/mcp"
        );
        assert_eq!(
            v["mcpServers"]["ouranix"]["headers"]["Authorization"],
            "Bearer sec123"
        );

        let oc = merge_agent_mcp_json(
            AgentTarget::OpenCode,
            None,
            "http://127.0.0.1:7860/mcp",
            None,
        )
        .unwrap();
        let v_oc: Value = serde_json::from_str(&oc).unwrap();
        assert_eq!(v_oc["mcp"]["ouranix"]["type"], "remote");
        assert_eq!(v_oc["mcp"]["ouranix"]["url"], "http://127.0.0.1:7860/mcp");

        let omp = merge_agent_mcp_json(
            AgentTarget::OhMyPi,
            Some(r#"{"mcpServers":{"other":{"type":"stdio","command":"npx"}}}"#),
            "http://127.0.0.1:7860/mcp",
            Some("omp-tok"),
        )
        .unwrap();
        let v_omp: Value = serde_json::from_str(&omp).unwrap();
        assert_eq!(v_omp["mcpServers"]["other"]["command"], "npx");
        assert_eq!(v_omp["mcpServers"]["ouranix"]["type"], "http");
        assert_eq!(
            v_omp["mcpServers"]["ouranix"]["url"],
            "http://127.0.0.1:7860/mcp"
        );
        assert_eq!(
            v_omp["mcpServers"]["ouranix"]["headers"]["Authorization"],
            "Bearer omp-tok"
        );
    }

    #[test]
    fn test_interactive_connect_installs_mcp_and_skills_and_handles_cancel() {
        let tmp = std::env::temp_dir().join(format!("ouranix_connect_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let fake_home = tmp.join("home");
        let fake_root = tmp.join("repo");
        fs::create_dir_all(fake_root.join("skills/ouranix_architect_complex")).unwrap();
        fs::create_dir_all(fake_root.join("skills/_shared")).unwrap();
        fs::create_dir_all(fake_root.join("scripts")).unwrap();
        fs::write(
            fake_root.join("skills/ouranix_architect_complex/SKILL.md"),
            "---\nname: ouranix_architect_complex\n---\n",
        )
        .unwrap();
        fs::write(
            fake_root.join("skills/_shared/ouranix-mcp-playbook.md"),
            "# shared",
        )
        .unwrap();
        fs::write(fake_root.join("scripts/ouranix_canvas.py"), "# canvas").unwrap();

        let opts = ConnectOptions {
            version: "1.4.4".to_string(),
            host: "127.0.0.1".to_string(),
            port: 7860,
            world: None,
            auth_token: Some("my-tok".to_string()),
            auth_token_source: Some(".env".to_string()),
            preset_agent: None,
            preset_install_skills: None,
            data_root: fake_root.clone(),
            dry_run: false,
            smoke: false,
        };

        // 1) Interactive select "4" (Antigravity) + "Y" (install skills)
        let mut input = io::Cursor::new(b"4\nY\n".to_vec());
        let mut output = Vec::new();
        run_connect_interactive(&opts, &fake_home, &mut input, &mut output).unwrap();
        let out_str = String::from_utf8(output).unwrap();
        assert!(out_str.contains("Welcome to Ouranix v1.4.4!"));
        assert!(out_str.contains("Install Ouranix-skills ?"));
        assert!(out_str.contains("ouranix_architect_complex"));
        assert!(out_str.contains("[OK] Installed 1 Ouranix skills"));
        assert!(fake_home.join(".gemini/config/mcp_config.json").is_file());
        assert!(
            fake_home
                .join(".gemini/config/skills/ouranix_architect_complex/scripts/ouranix_canvas.py")
                .is_file()
        );
        assert!(fake_home
            .join(".gemini/config/skills/ouranix_architect_complex/references/ouranix-mcp-playbook.md")
            .is_file());

        // 2) Interactive select "pi" + "N" (cancel skills)
        let mut input2 = io::Cursor::new(b"pi\nN\n".to_vec());
        let mut output2 = Vec::new();
        run_connect_interactive(&opts, &fake_home, &mut input2, &mut output2).unwrap();
        let out_str2 = String::from_utf8(output2).unwrap();
        assert!(out_str2.contains("Cancelled skills installation"));
        assert!(fake_home.join(".pi/agent/mcp.json").is_file());
        assert!(
            !fake_home
                .join(".pi/agent/skills/ouranix_architect_complex")
                .exists()
        );

        // 3) Interactive select "omp.sh" (Oh My Pi) + "Y" (install skills)
        let mut input_omp = io::Cursor::new(b"omp.sh\nY\n".to_vec());
        let mut output_omp = Vec::new();
        run_connect_interactive(&opts, &fake_home, &mut input_omp, &mut output_omp).unwrap();
        let out_str_omp = String::from_utf8(output_omp).unwrap();
        assert!(out_str_omp.contains("Oh My Pi (omp.sh)"));
        assert!(out_str_omp.contains("[OK] Installed 1 Ouranix skills"));
        let omp_cfg_path = fake_home.join(".omp/agent/mcp.json");
        assert!(omp_cfg_path.is_file());
        let omp_cfg: Value =
            serde_json::from_str(&fs::read_to_string(&omp_cfg_path).unwrap()).unwrap();
        assert_eq!(omp_cfg["mcpServers"]["ouranix"]["type"], "http");
        assert_eq!(
            omp_cfg["mcpServers"]["ouranix"]["url"],
            "http://127.0.0.1:7860/mcp"
        );
        assert_eq!(
            omp_cfg["mcpServers"]["ouranix"]["headers"]["Authorization"],
            "Bearer my-tok"
        );
        assert!(
            fake_home
                .join(".omp/agent/skills/ouranix_architect_complex/SKILL.md")
                .is_file()
        );
        assert!(
            fake_home
                .join(".omp/agent/skills/ouranix_architect_complex/scripts/ouranix_canvas.py")
                .is_file()
        );

        // 4) Interactive select "7" (Connect Later)
        let mut input3 = io::Cursor::new(b"7\n".to_vec());
        let mut output3 = Vec::new();
        run_connect_interactive(&opts, &fake_home, &mut input3, &mut output3).unwrap();
        let out_str3 = String::from_utf8(output3).unwrap();
        assert!(out_str3.contains("Skipped automatic agent connection"));
        assert!(out_str3.contains("http://127.0.0.1:7860/mcp"));

        // 5) Smoke build (`--smoke`) runs with 0 GPU, 0 client JAR, produces 0 blocking defects & files,
        //    and NEVER blocks connect when smoke fails on an unwritable path.
        let smoke_opts = ConnectOptions {
            smoke: true,
            preset_agent: Some("later".to_string()),
            ..opts.clone()
        };
        let mut smoke_in = io::Cursor::new(Vec::new());
        let mut smoke_out = Vec::new();
        run_connect_interactive(&smoke_opts, &fake_home, &mut smoke_in, &mut smoke_out).unwrap();
        let smoke_str = String::from_utf8(smoke_out).unwrap();
        assert!(
            smoke_str.contains("[SMOKE OK]") && smoke_str.contains("0 blocking defects"),
            "connect --smoke must produce 0-blocking starter house:\n{}",
            smoke_str
        );
        assert!(
            fake_root
                .join("projects/starter_first_house.ouranix")
                .is_file()
        );
        assert!(
            fake_root
                .join("exports/starter_first_house.litematic")
                .is_file()
        );
        assert!(fake_root.join("exports/starter_first_house.png").is_file());

        let _ = fs::remove_dir_all(&tmp);
    }
}
