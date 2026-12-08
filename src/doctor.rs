// Copyright (c) 2026 Ouranix Contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Local environment diagnostics (`ouranix doctor` and `GET /api/doctor`).
//!
//! Checks the 6 most common operational failure points in one shot:
//!   1. `data_dir` & write permissions (`assets/`, `projects/`, `audit.jsonl`)
//!   2. `ffmpeg` availability (for 60fps MP4 orbit/timelapse export)
//!   3. `client_jars/` & vanilla texture atlas status (extracted vs clean-room procedural fallback)
//!   4. GPU (`wgpu`) adapter vs CPU Rayon fallback
//!   5. Port occupancy (`7860` HTTP / `7861` Pure-TCP)
//!   6. `projects/` world integrity scan (surfaces corrupted snapshots skipped by Safe Mode)

use crate::projects::{CorruptedWorldEntry, scan_corrupted_projects};
use serde::Serialize;
use std::fs::{self, OpenOptions};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone)]
pub struct DoctorOptions {
    pub data_dir: PathBuf,
    pub host: String,
    pub port: u16,
    pub tcp_port: u16,
    pub no_gpu: bool,
    /// True when called inside a running `ouranix serve` instance (avoids flagging own bound ports as conflicts).
    pub live_server: bool,
    pub safe_mode: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct DataDirCheck {
    pub path: String,
    pub exists: bool,
    pub writable: bool,
    pub assets_meta_present: bool,
    pub audit_log_writable: bool,
    pub status: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fix: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FfmpegCheck {
    pub available: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    pub status: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fix: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ClientJarsCheck {
    pub dir: String,
    pub exists: bool,
    pub jar_count: usize,
    pub jars: Vec<String>,
    pub atlas_cached: bool,
    pub atlas_mode: String,
    pub status: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fix: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct GpuCheck {
    pub requested_enabled: bool,
    pub enabled: bool,
    pub fallback_cpu: bool,
    pub adapter_name: String,
    pub backend: String,
    pub device_type: String,
    pub status: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SinglePortCheck {
    pub host: String,
    pub port: u16,
    pub enabled: bool,
    pub available: bool,
    pub status: &'static str,
    pub detail: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fix: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PortsCheck {
    pub http: SinglePortCheck,
    pub tcp: SinglePortCheck,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProjectsCheck {
    pub dir: String,
    pub healthy_worlds: usize,
    pub corrupted_count: usize,
    pub corrupted_worlds: Vec<CorruptedWorldEntry>,
    pub status: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fix: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DoctorReport {
    pub ok: bool,
    pub overall_status: &'static str,
    pub version: String,
    pub os: String,
    pub arch: String,
    pub safe_mode: bool,
    pub data_dir: DataDirCheck,
    pub ffmpeg: FfmpegCheck,
    pub client_jars: ClientJarsCheck,
    pub gpu: GpuCheck,
    pub ports: PortsCheck,
    pub projects: ProjectsCheck,
    pub warnings: Vec<String>,
    pub errors: Vec<String>,
}

fn check_dir_writable(dir: &Path) -> bool {
    if !dir.exists() && fs::create_dir_all(dir).is_err() {
        return false;
    }
    let probe = dir.join(format!(".ouranix_doctor_probe_{}", std::process::id()));
    let ok = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(&probe)
        .is_ok();
    let _ = fs::remove_file(&probe);
    ok
}

fn check_ffmpeg() -> FfmpegCheck {
    if let Some(ff) = crate::studio_render::find_ffmpeg() {
        let ver_line = Command::new(&ff)
            .arg("-version")
            .output()
            .ok()
            .filter(|o| o.status.success())
            .and_then(|o| {
                String::from_utf8_lossy(&o.stdout)
                    .lines()
                    .next()
                    .map(|s| s.trim().to_string())
            });
        FfmpegCheck {
            available: true,
            path: Some(ff.to_string_lossy().into_owned()),
            version: ver_line,
            status: "ok",
            fix: None,
        }
    } else {
        let install_hint = if cfg!(windows) {
            "Install FFmpeg (`winget install Gyan.FFmpeg` or place `ffmpeg.exe` on PATH / next to `ouranix.exe`) to enable 60fps MP4 orbit/timelapse export."
        } else if cfg!(target_os = "macos") {
            "Install FFmpeg (`brew install ffmpeg`) to enable 60fps MP4 orbit/timelapse export."
        } else {
            "Install FFmpeg (`sudo apt install ffmpeg` or your distro package manager) to enable 60fps MP4 orbit/timelapse export."
        };
        FfmpegCheck {
            available: false,
            path: None,
            version: None,
            status: "warn",
            fix: Some(install_hint.to_string()),
        }
    }
}

fn check_client_jars(root: &Path) -> ClientJarsCheck {
    let dir = root.join("client_jars");
    let exists = dir.is_dir();
    let mut jars = Vec::new();
    if exists && let Ok(rd) = fs::read_dir(&dir) {
        for ent in rd.flatten() {
            let p = ent.path();
            if p.is_file()
                && p.extension()
                    .and_then(|s| s.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("jar"))
            {
                jars.push(ent.file_name().to_string_lossy().into_owned());
            }
        }
        jars.sort();
    }
    let assets_dir = root.join("assets");
    let atlas_cached = assets_dir.join("atlas.png").is_file();
    let atlas_mode = if atlas_cached {
        "vanilla_jar_cached".to_string()
    } else if !jars.is_empty() {
        "vanilla_jar_ready_to_extract".to_string()
    } else {
        "procedural_fallback".to_string()
    };
    let (status, fix) = if atlas_cached || !jars.is_empty() {
        ("ok", None)
    } else {
        (
            "warn",
            Some(format!(
                "No Minecraft client `.jar` found in '{}'; clean-room procedural textures will be used. Drop a vanilla client `.jar` (e.g. 1.21.11.jar) into `client_jars/` or use the Studio modal for authentic vanilla textures.",
                dir.display()
            )),
        )
    };
    ClientJarsCheck {
        dir: dir.to_string_lossy().into_owned(),
        exists,
        jar_count: jars.len(),
        jars,
        atlas_cached,
        atlas_mode,
        status,
        fix,
    }
}

fn check_single_port(
    host: &str,
    port: u16,
    label: &str,
    live_server: bool,
    flag_name: &str,
) -> SinglePortCheck {
    if port == 0 {
        return SinglePortCheck {
            host: host.to_string(),
            port,
            enabled: false,
            available: true,
            status: "ok",
            detail: format!("{} disabled (--{} 0)", label, flag_name),
            fix: None,
        };
    }
    if live_server {
        return SinglePortCheck {
            host: host.to_string(),
            port,
            enabled: true,
            available: true,
            status: "ok",
            detail: format!("Listening (active Ouranix server on {}:{})", host, port),
            fix: None,
        };
    }
    let bind_addr = format!("{}:{}", host, port);
    match TcpListener::bind(&bind_addr) {
        Ok(listener) => {
            drop(listener);
            SinglePortCheck {
                host: host.to_string(),
                port,
                enabled: true,
                available: true,
                status: "ok",
                detail: format!("Port {} is free on {}", port, host),
                fix: None,
            }
        }
        Err(e) => {
            let suggested = port.saturating_add(10);
            SinglePortCheck {
                host: host.to_string(),
                port,
                enabled: true,
                available: false,
                status: "warn",
                detail: format!("Port {} on {} is already in use ({})", port, host, e),
                fix: Some(format!(
                    "Close the existing process on port {} (possibly another Ouranix instance) or launch with `ouranix serve --{} {}`.",
                    port, flag_name, suggested
                )),
            }
        }
    }
}

pub fn run_doctor(opts: &DoctorOptions) -> DoctorReport {
    let mut warnings = Vec::new();
    let mut errors = Vec::new();

    // 1. data_dir & writability
    let exists = opts.data_dir.is_dir();
    let writable = check_dir_writable(&opts.data_dir);
    let assets_dir = opts.data_dir.join("assets");
    let assets_meta_present = assets_dir.join("atlas_meta.json").is_file();
    let audit_log_writable = crate::audit_log::AuditLogger::new(opts.data_dir.join("audit.jsonl"))
        .check_writable()
        .is_ok();
    let data_dir_check = if writable && audit_log_writable {
        DataDirCheck {
            path: opts.data_dir.to_string_lossy().into_owned(),
            exists: true,
            writable,
            assets_meta_present,
            audit_log_writable,
            status: "ok",
            fix: None,
        }
    } else {
        let msg = format!(
            "Data directory '{}' is not writable (avoid installing inside read-only Program Files); pass `--data-dir <writable_dir>` or set `OURANIX_DATA_DIR`.",
            opts.data_dir.display()
        );
        errors.push(msg.clone());
        DataDirCheck {
            path: opts.data_dir.to_string_lossy().into_owned(),
            exists,
            writable,
            assets_meta_present,
            audit_log_writable,
            status: "error",
            fix: Some(msg),
        }
    };

    // 2. ffmpeg
    let ffmpeg = check_ffmpeg();
    if let Some(ref f) = ffmpeg.fix {
        warnings.push(format!("ffmpeg missing: {}", f));
    }

    // 3. client_jars & vanilla atlas
    let client_jars = check_client_jars(&opts.data_dir);
    if let Some(ref f) = client_jars.fix {
        warnings.push(format!("client_jars: {}", f));
    }

    // 4. GPU vs CPU Rayon fallback
    let gpu_st = if opts.live_server {
        crate::gpu::gpu_status()
    } else {
        crate::gpu::init_gpu(&assets_dir, !opts.no_gpu)
    };
    let gpu_check = if gpu_st.enabled {
        GpuCheck {
            requested_enabled: !opts.no_gpu,
            enabled: true,
            fallback_cpu: false,
            adapter_name: gpu_st.adapter_name,
            backend: gpu_st.backend,
            device_type: gpu_st.device_type,
            status: "ok",
            note: None,
        }
    } else {
        let note = if opts.no_gpu {
            "CPU Rayon fallback explicitly requested via --no-gpu (all features remain available)."
                .to_string()
        } else {
            "No usable wgpu GPU adapter detected; automatically using multi-core CPU Rayon fallback (all features remain available, offline renders are slower).".to_string()
        };
        if !opts.no_gpu {
            warnings.push(format!("gpu: {}", note));
        }
        GpuCheck {
            requested_enabled: !opts.no_gpu,
            enabled: false,
            fallback_cpu: true,
            adapter_name: gpu_st.adapter_name,
            backend: gpu_st.backend,
            device_type: gpu_st.device_type,
            status: if opts.no_gpu { "ok" } else { "warn" },
            note: Some(note),
        }
    };

    // 5. Ports
    let http_port = check_single_port(&opts.host, opts.port, "HTTP/MCP", opts.live_server, "port");
    let tcp_port = check_single_port(
        &opts.host,
        opts.tcp_port,
        "Pure-TCP Weak",
        opts.live_server,
        "tcp-port",
    );
    if let Some(ref f) = http_port.fix {
        warnings.push(format!("port {}: {}", opts.port, f));
    }
    if let Some(ref f) = tcp_port.fix {
        warnings.push(format!("tcp-port {}: {}", opts.tcp_port, f));
    }

    // 6. Projects integrity
    let projects_dir = opts.data_dir.join("projects");
    let (healthy_worlds, corrupted_worlds) = scan_corrupted_projects(&projects_dir);
    let projects = if corrupted_worlds.is_empty() {
        ProjectsCheck {
            dir: projects_dir.to_string_lossy().into_owned(),
            healthy_worlds,
            corrupted_count: 0,
            corrupted_worlds,
            status: "ok",
            fix: None,
        }
    } else {
        let cnt = corrupted_worlds.len();
        let fix = format!(
            "Found {} corrupted project file(s) in '{}'. Ouranix skips them automatically; run `ouranix serve --safe-mode` to boot cleanly without loading previous sessions or mods.",
            cnt,
            projects_dir.display()
        );
        warnings.push(fix.clone());
        ProjectsCheck {
            dir: projects_dir.to_string_lossy().into_owned(),
            healthy_worlds,
            corrupted_count: cnt,
            corrupted_worlds,
            status: "warn",
            fix: Some(fix),
        }
    };

    let overall_status = if !errors.is_empty() {
        "error"
    } else if !warnings.is_empty() {
        "warn"
    } else {
        "ok"
    };

    DoctorReport {
        ok: errors.is_empty(),
        overall_status,
        version: env!("CARGO_PKG_VERSION").to_string(),
        os: std::env::consts::OS.to_string(),
        arch: std::env::consts::ARCH.to_string(),
        safe_mode: opts.safe_mode,
        data_dir: data_dir_check,
        ffmpeg,
        client_jars,
        gpu: gpu_check,
        ports: PortsCheck {
            http: http_port,
            tcp: tcp_port,
        },
        projects,
        warnings,
        errors,
    }
}

pub fn format_doctor_human(r: &DoctorReport) -> String {
    let tag = |st: &str| match st {
        "ok" => "[OK]  ",
        "warn" => "[WARN]",
        _ => "[FAIL]",
    };
    let mut lines = Vec::new();
    lines.push(format!(
        "Ouranix Doctor — v{} ({}/{}) [overall: {}]",
        r.version,
        r.os,
        r.arch,
        r.overall_status.to_ascii_uppercase()
    ));
    lines.push("------------------------------------------------------------------------".into());
    lines.push(format!(
        "{} Data Dir   : {} (writable={}, audit_log={}, assets_meta={})",
        tag(r.data_dir.status),
        r.data_dir.path,
        r.data_dir.writable,
        r.data_dir.audit_log_writable,
        r.data_dir.assets_meta_present
    ));
    if let Some(ref f) = r.data_dir.fix {
        lines.push(format!("       -> Fix: {}", f));
    }

    if r.ffmpeg.available {
        lines.push(format!(
            "{} FFmpeg     : {} ({})",
            tag(r.ffmpeg.status),
            r.ffmpeg.path.as_deref().unwrap_or("found"),
            r.ffmpeg.version.as_deref().unwrap_or("executable")
        ));
    } else {
        lines.push(format!(
            "{} FFmpeg     : NOT FOUND (60fps MP4 orbit/timelapse export unavailable)",
            tag(r.ffmpeg.status)
        ));
        if let Some(ref f) = r.ffmpeg.fix {
            lines.push(format!("       -> Fix: {}", f));
        }
    }

    lines.push(format!(
        "{} Client JAR : {} (jars={}, atlas_cached={}, mode={})",
        tag(r.client_jars.status),
        r.client_jars.dir,
        r.client_jars.jar_count,
        r.client_jars.atlas_cached,
        r.client_jars.atlas_mode
    ));
    if let Some(ref f) = r.client_jars.fix {
        lines.push(format!("       -> Fix: {}", f));
    }

    if r.gpu.enabled {
        lines.push(format!(
            "{} GPU Compute: ENABLED ({} via {} · {})",
            tag(r.gpu.status),
            r.gpu.adapter_name,
            r.gpu.backend,
            r.gpu.device_type
        ));
    } else {
        lines.push(format!(
            "{} GPU Compute: CPU Rayon Fallback ({})",
            tag(r.gpu.status),
            r.gpu.note.as_deref().unwrap_or("fallback")
        ));
    }

    lines.push(format!(
        "{} HTTP Port  : {}",
        tag(r.ports.http.status),
        r.ports.http.detail
    ));
    if let Some(ref f) = r.ports.http.fix {
        lines.push(format!("       -> Fix: {}", f));
    }
    lines.push(format!(
        "{} TCP Port   : {}",
        tag(r.ports.tcp.status),
        r.ports.tcp.detail
    ));
    if let Some(ref f) = r.ports.tcp.fix {
        lines.push(format!("       -> Fix: {}", f));
    }

    lines.push(format!(
        "{} Projects   : {} healthy world(s), {} corrupted file(s) ({})",
        tag(r.projects.status),
        r.projects.healthy_worlds,
        r.projects.corrupted_count,
        r.projects.dir
    ));
    if let Some(ref f) = r.projects.fix {
        lines.push(format!("       -> Fix: {}", f));
    }
    for c in &r.projects.corrupted_worlds {
        lines.push(format!("       - [{}] {}: {}", c.kind, c.file, c.error));
    }

    lines.push("------------------------------------------------------------------------".into());
    lines.push(
        "Need help? Export a diagnostic bundle with `ouranix diag` and attach it to a GitHub Issue or QQ Group 1134551346."
            .into(),
    );
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_doctor_checks_ports_projects_and_safe_mode_scan() {
        let tmp = std::env::temp_dir().join(format!("ouranix_doctor_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(tmp.join("projects")).unwrap();
        fs::create_dir_all(tmp.join("client_jars")).unwrap();

        // Plant a corrupted world file and corrupted json to verify non-crashing detection
        fs::write(tmp.join("projects").join("broken.ouranix"), b"NOT_OURANIX").unwrap();
        fs::write(tmp.join("projects").join("broken.json"), b"{bad json").unwrap();

        // Occupy a local ephemeral port to verify port-in-use detection
        let occupied = TcpListener::bind("127.0.0.1:0").unwrap();
        let busy_port = occupied.local_addr().unwrap().port();
        let free_listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let free_port = free_listener.local_addr().unwrap().port();
        drop(free_listener);

        let report = run_doctor(&DoctorOptions {
            data_dir: tmp.clone(),
            host: "127.0.0.1".to_string(),
            port: busy_port,
            tcp_port: free_port,
            no_gpu: true,
            live_server: false,
            safe_mode: false,
        });

        assert!(report.ok, "Warnings should not mark data_dir error");
        assert_eq!(report.overall_status, "warn");
        assert!(report.data_dir.writable);
        assert!(!report.ports.http.available);
        assert!(report.ports.tcp.available);
        assert_eq!(report.projects.corrupted_count, 2);
        assert!(report.gpu.fallback_cpu);
        let human = format_doctor_human(&report);
        assert!(human.contains("Ouranix Doctor"));
        assert!(human.contains("1134551346"));

        drop(occupied);
        let _ = fs::remove_dir_all(&tmp);
    }
}
