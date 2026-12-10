// Copyright (c) 2026 Ouranix Contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Layered `.env` and `configs/ouranix.env` persistent configuration loader.
//!
//! Precedence (highest to lowest):
//! 1. Explicit CLI flags (handled by caller in `main.rs`)
//! 2. Real process environment variables (`std::env::var`)
//! 3. `.env` in current working directory
//! 4. `.env` in Ouranix data root (when different from CWD)
//! 5. `configs/ouranix.env` and `configs/.env` in data root (and CWD if different)
//!
//! Pure-Rust, zero `unsafe` (`std::env::set_var` is never called), and deterministic in tests.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default)]
pub struct EnvConfig {
    values: BTreeMap<String, (String, String)>,
    loaded_files: Vec<PathBuf>,
}

impl EnvConfig {
    /// Load `.env` and `configs/ouranix.env` candidates around `cwd` and `data_root`.
    /// Real process environment variables always win over file entries when queried via `get()`.
    pub fn load(cwd: Option<&Path>, data_root: Option<&Path>) -> Self {
        let mut candidates: Vec<PathBuf> = Vec::new();
        let mut push_unique = |p: PathBuf| {
            if !candidates.iter().any(|existing| existing == &p) {
                candidates.push(p);
            }
        };

        if let Some(dir) = cwd {
            push_unique(dir.join(".env"));
        }
        if let Some(root) = data_root {
            push_unique(root.join(".env"));
            push_unique(root.join("configs").join("ouranix.env"));
            push_unique(root.join("configs").join(".env"));
        }
        if let Some(dir) = cwd {
            push_unique(dir.join("configs").join("ouranix.env"));
            push_unique(dir.join("configs").join(".env"));
        }

        Self::load_from_paths(&candidates)
    }

    pub fn load_from_paths(paths: &[PathBuf]) -> Self {
        let mut cfg = Self::default();
        for path in paths {
            if !path.is_file() {
                continue;
            }
            let Ok(raw) = fs::read_to_string(path) else {
                continue;
            };
            let source_label = path.display().to_string();
            let parsed = parse_dotenv(&raw);
            for (k, v) in parsed {
                // Earlier file in priority list wins over later file
                cfg.values.entry(k).or_insert((v, source_label.clone()));
            }
            cfg.loaded_files.push(path.clone());
        }
        cfg
    }

    /// Files that were found and parsed (in priority order).
    pub fn loaded_files(&self) -> &[PathBuf] {
        &self.loaded_files
    }

    /// Resolve a variable with precedence: process env > loaded `.env` / `configs/ouranix.env`.
    /// Returns `(value, source_label)` when present and non-empty after trimming.
    pub fn get_with_source(&self, key: &str) -> Option<(String, String)> {
        if let Ok(v) = std::env::var(key) {
            let trimmed = v.trim();
            if !trimmed.is_empty() {
                return Some((trimmed.to_string(), format!("env:{key}")));
            }
        }
        self.values.get(key).and_then(|(v, src)| {
            let trimmed = v.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some((trimmed.to_string(), src.clone()))
            }
        })
    }

    pub fn get(&self, key: &str) -> Option<String> {
        self.get_with_source(key).map(|(v, _)| v)
    }

    pub fn get_u16(&self, key: &str) -> Option<u16> {
        self.get(key).and_then(|v| v.parse::<u16>().ok())
    }

    pub fn get_bool(&self, key: &str) -> Option<bool> {
        self.get(key)
            .and_then(|v| match v.to_ascii_lowercase().as_str() {
                "1" | "true" | "yes" | "on" => Some(true),
                "0" | "false" | "no" | "off" => Some(false),
                _ => None,
            })
    }

    /// Resolve `OURANIX_AUTH_TOKEN` (falling back to legacy `OURANOS_AUTH_TOKEN`).
    pub fn auth_token_with_source(&self) -> Option<(String, String)> {
        self.get_with_source("OURANIX_AUTH_TOKEN")
            .or_else(|| self.get_with_source("OURANOS_AUTH_TOKEN"))
    }

    pub fn auth_token(&self) -> Option<String> {
        self.auth_token_with_source().map(|(v, _)| v)
    }
}

/// Parse standard `.env` syntax: comments (`#`), optional `export ` prefix, single/double quotes,
/// escape sequences in double quotes, inline comments on unquoted values, and UTF-8 BOM.
pub fn parse_dotenv(input: &str) -> Vec<(String, String)> {
    let content = input.strip_prefix('\u{feff}').unwrap_or(input);
    let mut out = Vec::new();
    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let line = line
            .strip_prefix("export ")
            .or_else(|| line.strip_prefix("export\t"))
            .map(str::trim_start)
            .unwrap_or(line);
        let Some((k_raw, v_raw)) = line.split_once('=') else {
            continue;
        };
        let key = k_raw.trim();
        if key.is_empty() || !key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
            continue;
        }
        let val = parse_dotenv_value(v_raw.trim());
        out.push((key.to_string(), val));
    }
    out
}

fn parse_dotenv_value(raw: &str) -> String {
    if raw.len() >= 2 && raw.starts_with('"') && raw.ends_with('"') {
        let inner = &raw[1..raw.len() - 1];
        let mut s = String::with_capacity(inner.len());
        let mut chars = inner.chars();
        while let Some(c) = chars.next() {
            if c == '\\' {
                match chars.next() {
                    Some('n') => s.push('\n'),
                    Some('r') => s.push('\r'),
                    Some('t') => s.push('\t'),
                    Some('"') => s.push('"'),
                    Some('\\') => s.push('\\'),
                    Some(other) => {
                        s.push('\\');
                        s.push(other);
                    }
                    None => s.push('\\'),
                }
            } else {
                s.push(c);
            }
        }
        return s;
    }
    if raw.len() >= 2 && raw.starts_with('\'') && raw.ends_with('\'') {
        return raw[1..raw.len() - 1].to_string();
    }
    // Strip unquoted trailing inline comment (` # ...`)
    let mut prev_ws = false;
    for (idx, ch) in raw.char_indices() {
        if ch == '#' && prev_ws {
            return raw[..idx].trim_end().to_string();
        }
        prev_ws = ch.is_whitespace();
    }
    raw.to_string()
}

/// Mask a secret token for safe status logging (never prints the full secret).
pub fn mask_token(token: &str) -> String {
    let chars: Vec<char> = token.chars().collect();
    if chars.len() <= 6 {
        "****".to_string()
    } else {
        let prefix: String = chars[..2].iter().collect();
        let suffix: String = chars[chars.len() - 2..].iter().collect();
        format!("{prefix}****{suffix} ({} chars)", chars.len())
    }
}

/// Persist or update `OURANIX_AUTH_TOKEN` inside `<root>/configs/ouranix.env`, preserving any
/// other existing lines/comments in that file.
pub fn save_auth_token_to_configs(root: &Path, token: &str) -> Result<PathBuf, String> {
    let clean = token.trim();
    if clean.is_empty() {
        return Err("Auth token cannot be empty".to_string());
    }
    if clean.contains('\n') || clean.contains('\r') {
        return Err("Auth token cannot contain newline characters".to_string());
    }
    let cfg_dir = root.join("configs");
    fs::create_dir_all(&cfg_dir)
        .map_err(|e| format!("Failed to create {}: {}", cfg_dir.display(), e))?;
    let env_path = cfg_dir.join("ouranix.env");
    let escaped = clean.replace('\\', "\\\\").replace('"', "\\\"");
    let new_line = format!("OURANIX_AUTH_TOKEN=\"{escaped}\"");

    let next_content = if env_path.is_file() {
        let existing = fs::read_to_string(&env_path).unwrap_or_default();
        let mut replaced = false;
        let mut lines: Vec<String> = existing
            .lines()
            .map(|l| {
                let t = l.trim();
                let stripped = t.strip_prefix("export ").map(str::trim_start).unwrap_or(t);
                if stripped.starts_with("OURANIX_AUTH_TOKEN=") {
                    replaced = true;
                    new_line.clone()
                } else {
                    l.to_string()
                }
            })
            .collect();
        if !replaced {
            if !lines.is_empty() && !lines.last().is_some_and(|l| l.is_empty()) {
                lines.push(String::new());
            }
            lines.push(new_line);
        }
        lines.join("\n") + "\n"
    } else {
        format!(
            "# Ouranix persistent local environment configuration (ignored by Git)\n{new_line}\n"
        )
    };

    fs::write(&env_path, next_content)
        .map_err(|e| format!("Failed to write {}: {}", env_path.display(), e))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Err(e) = fs::set_permissions(&env_path, fs::Permissions::from_mode(0o600)) {
            eprintln!(
                "[Ouranix SECURITY WARN] Failed to tighten permissions to 0600 on {}: {}",
                env_path.display(),
                e
            );
        }
    }
    Ok(env_path)
}

/// Inspect a plaintext `.env` / `configs/ouranix.env` file carrying `OURANIX_AUTH_TOKEN` and return
/// a startup warning when the file is readable on disk (and flag overly-permissive non-`0600` POSIX modes).
pub fn audit_plaintext_token_file(path: &Path) -> Option<String> {
    if !path.is_file() {
        return None;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(meta) = fs::metadata(path) {
            let mode = meta.permissions().mode() & 0o777;
            if (mode & 0o077) != 0 {
                return Some(format!(
                    "Plaintext OURANIX_AUTH_TOKEN file '{}' has overly permissive mode {:04o} (readable/writable by group/others). Run `chmod 600 {}` or supply OURANIX_AUTH_TOKEN via environment variable.",
                    path.display(),
                    mode,
                    path.display()
                ));
            }
        }
        Some(format!(
            "OURANIX_AUTH_TOKEN loaded from plaintext file '{}' (mode 0600). For multi-user or shared hosts, prefer setting the OURANIX_AUTH_TOKEN environment variable directly.",
            path.display()
        ))
    }
    #[cfg(not(unix))]
    {
        Some(format!(
            "OURANIX_AUTH_TOKEN loaded from plaintext file '{}'. Ensure OS file ACLs restrict access to your user account only (e.g. `icacls`), or pass OURANIX_AUTH_TOKEN via environment variable.",
            path.display()
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_dotenv_variants() {
        let raw = "\u{feff}# Comment\n\
            OURANIX_AUTH_TOKEN=my-secret-token # inline comment\n\
            export OURANIX_PORT=\"7890\"\n\
            OURANIX_HOST='127.0.0.1'\n\
            OURANIX_ALLOW_REMOTE=true\n\
            ESCAPED=\"a\\\"b\\\\c\"\n\
            INVALID KEY=skip\n";
        let pairs: BTreeMap<String, String> = parse_dotenv(raw).into_iter().collect();
        assert_eq!(
            pairs.get("OURANIX_AUTH_TOKEN").map(String::as_str),
            Some("my-secret-token")
        );
        assert_eq!(pairs.get("OURANIX_PORT").map(String::as_str), Some("7890"));
        assert_eq!(
            pairs.get("OURANIX_HOST").map(String::as_str),
            Some("127.0.0.1")
        );
        assert_eq!(
            pairs.get("OURANIX_ALLOW_REMOTE").map(String::as_str),
            Some("true")
        );
        assert_eq!(pairs.get("ESCAPED").map(String::as_str), Some("a\"b\\c"));
        assert!(!pairs.contains_key("INVALID KEY"));
    }

    #[test]
    fn test_layered_precedence_and_save_to_configs() {
        let tmp = std::env::temp_dir().join(format!("ouranix_env_cfg_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(tmp.join("configs")).unwrap();

        // Save persistent token into configs/ouranix.env
        let saved = save_auth_token_to_configs(&tmp, "cfg-token-12345").unwrap();
        assert!(saved.is_file());
        let warn = audit_plaintext_token_file(&saved)
            .expect("plaintext disk token file must emit startup warning");
        assert!(
            warn.contains("OURANIX_AUTH_TOKEN"),
            "Warning should mention OURANIX_AUTH_TOKEN: {warn}"
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&saved).unwrap().permissions().mode() & 0o777;
            assert_eq!(
                mode, 0o600,
                "save_auth_token_to_configs must enforce 0600 on Unix"
            );
            assert!(
                !warn.contains("overly permissive"),
                "0600 token file must not trigger overly-permissive error: {warn}"
            );
            fs::set_permissions(&saved, fs::Permissions::from_mode(0o644)).unwrap();
            let loose_warn = audit_plaintext_token_file(&saved).unwrap();
            assert!(
                loose_warn.contains("overly permissive") && loose_warn.contains("0644"),
                "0644 token file must flag overly permissive mode: {loose_warn}"
            );
        }
        assert!(audit_plaintext_token_file(&tmp.join("does_not_exist.env")).is_none());
        let cfg1 = EnvConfig::load(Some(&tmp), Some(&tmp));
        assert_eq!(
            cfg1.get("OURANIX_AUTH_TOKEN").as_deref(),
            Some("cfg-token-12345")
        );

        // Root .env overrides configs/ouranix.env
        fs::write(
            tmp.join(".env"),
            "OURANIX_AUTH_TOKEN=root-dot-env\nOURANIX_PORT=7888\n",
        )
        .unwrap();
        let cfg2 = EnvConfig::load(Some(&tmp), Some(&tmp));
        assert_eq!(
            cfg2.get("OURANIX_AUTH_TOKEN").as_deref(),
            Some("root-dot-env")
        );
        assert_eq!(cfg2.get_u16("OURANIX_PORT"), Some(7888));

        // Updating configs/ouranix.env preserves other lines
        fs::write(
            &saved,
            "# keep me\nOURANIX_PORT=7900\nOURANIX_AUTH_TOKEN=old\n",
        )
        .unwrap();
        save_auth_token_to_configs(&tmp, "new-secret").unwrap();
        let updated = fs::read_to_string(&saved).unwrap();
        assert!(updated.contains("# keep me"));
        assert!(updated.contains("OURANIX_PORT=7900"));
        assert!(updated.contains("OURANIX_AUTH_TOKEN=\"new-secret\""));

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_mask_token_hides_middle() {
        assert_eq!(mask_token("abc"), "****");
        assert_eq!(mask_token("supersecret99"), "su****99 (13 chars)");
    }
}
