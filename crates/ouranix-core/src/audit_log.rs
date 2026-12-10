//! Structured, bounded, secret-redacting JSONL audit logging for Ouranix.
//!
//! Records every MCP `tools/call`, Pure-TCP NDJSON op, and mutating/blocked HTTP request to
//! `<root>/audit.jsonl` (with automatic 10 MiB size rotation to `audit.jsonl.1`) so operators can
//! answer *who* called *which tool/endpoint*, *with what sanitized parameters*, *on which world*,
//! *when*, and *whether it succeeded or was blocked*.

use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::VecDeque;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// Rotate `audit.jsonl` -> `audit.jsonl.1` once it exceeds 10 MiB so audit logs never fill disk.
pub const MAX_AUDIT_LOG_BYTES: u64 = 10 * 1024 * 1024;
/// In-memory ring buffer capacity for `ouranix diag` / `GET /api/diag`.
pub const TOOL_CALL_RING_CAPACITY: usize = 50;

const MAX_STR_LEN: usize = 160;
const MAX_ARRAY_ITEMS: usize = 12;
const MAX_OBJECT_KEYS: usize = 24;
const MAX_DEPTH: usize = 3;

#[derive(Debug, Clone, Default, Serialize)]
pub struct AuditRecord {
    pub ts_unix_ms: u64,
    pub channel: &'static str,
    pub actor: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub world_id: Option<String>,
    pub op: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
    pub status: &'static str,
    pub duration_ms: u64,
    pub args_summary: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dry_run: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub op_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub replayed: Option<bool>,
}

/// Compact secret-redacted record stored in the 50-entry diagnostic ring buffer (`ouranix diag`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolCallRingEntry {
    pub seq: u64,
    pub ts_unix_ms: u64,
    pub transport: String,
    pub tool: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub world_id: Option<String>,
    pub args_summary: Value,
    pub duration_ms: u64,
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error_code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error_message: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub world_revision: Option<u64>,
}

struct AuditSink {
    path: Option<PathBuf>,
    max_bytes: u64,
}

pub struct AuditLogger {
    sink: Mutex<AuditSink>,
    write_failures: AtomicU64,
    warned_once: AtomicBool,
    ring: Mutex<VecDeque<ToolCallRingEntry>>,
    ring_seq: AtomicU64,
}

impl AuditLogger {
    /// Create a persistent JSONL audit logger writing to `path` (auto-creates parent directory).
    pub fn new(path: PathBuf) -> Self {
        Self::with_max_bytes(Some(path), MAX_AUDIT_LOG_BYTES)
    }

    /// Create a no-op logger (useful for unit tests that do not need disk output).
    pub fn noop() -> Self {
        Self::with_max_bytes(None, MAX_AUDIT_LOG_BYTES)
    }

    pub fn with_max_bytes(path: Option<PathBuf>, max_bytes: u64) -> Self {
        Self {
            sink: Mutex::new(AuditSink {
                path,
                max_bytes: max_bytes.max(4096),
            }),
            write_failures: AtomicU64::new(0),
            warned_once: AtomicBool::new(false),
            ring: Mutex::new(VecDeque::with_capacity(TOOL_CALL_RING_CAPACITY)),
            ring_seq: AtomicU64::new(1),
        }
    }

    /// Push a sanitized tool call into the bounded 50-entry diagnostic ring buffer.
    pub fn record_tool_call(&self, mut entry: ToolCallRingEntry) {
        entry.seq = self.ring_seq.fetch_add(1, Ordering::Relaxed);
        let mut g = self.ring.lock();
        if g.len() >= TOOL_CALL_RING_CAPACITY {
            g.pop_front();
        }
        g.push_back(entry);
    }

    /// Snapshot up to the last 50 tool calls in chronological order for `ouranix diag` / `/api/diag`.
    pub fn recent_tool_calls(&self) -> Vec<ToolCallRingEntry> {
        self.ring.lock().iter().cloned().collect()
    }

    pub fn path(&self) -> Option<PathBuf> {
        self.sink.lock().path.clone()
    }

    /// Number of failed audit-log write attempts since server startup (observable via `/api/info`).
    pub fn write_failures(&self) -> u64 {
        self.write_failures.load(Ordering::Relaxed)
    }

    /// Startup self-check verifying the audit log parent directory and target file are writable.
    pub fn check_writable(&self) -> Result<(), String> {
        let sink = self.sink.lock();
        let Some(ref path) = sink.path else {
            return Ok(());
        };
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent).map_err(|e| {
                format!(
                    "Failed creating audit log directory '{}': {}",
                    parent.display(),
                    e
                )
            })?;
        }
        OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .map_err(|e| format!("Audit log '{}' is not writable: {}", path.display(), e))?;
        Ok(())
    }

    fn note_write_failure(&self, path: &Path, stage: &str, err: impl std::fmt::Display) {
        let total = self.write_failures.fetch_add(1, Ordering::Relaxed) + 1;
        let is_first = !self.warned_once.swap(true, Ordering::AcqRel);
        if is_first || total.is_multiple_of(1000) {
            eprintln!(
                "[Ouranix AUDIT ERROR] Failed {} '{}': {} (total_write_failures={})",
                stage,
                path.display(),
                err,
                total
            );
        }
    }

    /// Append one structured JSONL audit event. Failures are never silently swallowed: they
    /// increment `write_failures()` and log loudly to `stderr` on first occurrence (and every 1000th).
    pub fn record(&self, rec: AuditRecord) {
        let sink = self.sink.lock();
        let Some(ref path) = sink.path else {
            return;
        };
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
            && let Err(e) = fs::create_dir_all(parent)
        {
            self.note_write_failure(path, "creating parent dir for", e);
            return;
        }
        // Rotate once the active file exceeds `max_bytes`.
        if let Ok(meta) = fs::metadata(path)
            && meta.len() >= sink.max_bytes
        {
            let rotated = rotated_backup_path(path);
            let _ = fs::remove_file(&rotated);
            if let Err(e) = fs::rename(path, &rotated) {
                self.note_write_failure(path, "rotating", e);
            }
        }
        let line = match serde_json::to_string(&rec) {
            Ok(s) => s,
            Err(e) => {
                self.note_write_failure(path, "serializing entry for", e);
                return;
            }
        };
        match OpenOptions::new().create(true).append(true).open(path) {
            Ok(mut f) => {
                if let Err(e) = writeln!(f, "{}", line) {
                    self.note_write_failure(path, "writing entry to", e);
                }
            }
            Err(e) => {
                self.note_write_failure(path, "opening", e);
            }
        }
    }
}

fn rotated_backup_path(path: &Path) -> PathBuf {
    let mut os = path.as_os_str().to_os_string();
    os.push(".1");
    PathBuf::from(os)
}

pub fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn is_sensitive_key(key: &str) -> bool {
    let k = key.to_ascii_lowercase();
    k.contains("token")
        || k.contains("password")
        || k.contains("passwd")
        || k.contains("secret")
        || k.contains("authorization")
        || k.contains("cookie")
        || k.contains("api_key")
        || k.contains("apikey")
        || k.contains("credential")
        || k.contains("private_key")
}

pub fn truncate_audit_text(raw: &str, max_chars: usize) -> String {
    let count = raw.chars().count();
    if count <= max_chars {
        raw.to_string()
    } else {
        let prefix: String = raw.chars().take(max_chars.saturating_sub(24)).collect();
        format!("{}...({} chars)", prefix, count)
    }
}

/// Produce a compact, bounded, secret-redacted JSON summary of tool/request arguments.
pub fn summarize_args_redacted(val: &Value) -> Value {
    summarize_inner(val, 0)
}

fn summarize_inner(val: &Value, depth: usize) -> Value {
    match val {
        Value::Null | Value::Bool(_) | Value::Number(_) => val.clone(),
        Value::String(s) => Value::String(truncate_audit_text(s, MAX_STR_LEN)),
        Value::Array(arr) => {
            if depth >= MAX_DEPTH || arr.len() > MAX_ARRAY_ITEMS {
                Value::String(format!("[{} items]", arr.len()))
            } else {
                Value::Array(arr.iter().map(|v| summarize_inner(v, depth + 1)).collect())
            }
        }
        Value::Object(map) => {
            if depth >= MAX_DEPTH {
                return Value::String(format!("{{{} keys}}", map.len()));
            }
            let mut out = Map::new();
            let mut omitted = 0usize;
            for (idx, (k, v)) in map.iter().enumerate() {
                if idx >= MAX_OBJECT_KEYS {
                    omitted += 1;
                    continue;
                }
                if is_sensitive_key(k) {
                    out.insert(k.clone(), Value::String("[REDACTED]".to_string()));
                } else {
                    out.insert(k.clone(), summarize_inner(v, depth + 1));
                }
            }
            if omitted > 0 {
                out.insert("__omitted_keys".to_string(), json!(omitted));
            }
            Value::Object(out)
        }
    }
}

/// Sanitize a query string for audit logging by redacting sensitive keys (e.g. `token=...`).
pub fn sanitize_query_for_audit(query: Option<&str>) -> Value {
    let Some(q) = query.filter(|s| !s.is_empty()) else {
        return Value::Null;
    };
    let mut out = Map::new();
    for pair in q.split('&').take(MAX_OBJECT_KEYS) {
        if let Some((k, v)) = pair.split_once('=') {
            if is_sensitive_key(k)
                || k.eq_ignore_ascii_case("code")
                || k.eq_ignore_ascii_case("exchange_code")
            {
                out.insert(k.to_string(), Value::String("[REDACTED]".to_string()));
            } else {
                out.insert(
                    k.to_string(),
                    Value::String(truncate_audit_text(v, MAX_STR_LEN)),
                );
            }
        } else if !pair.is_empty() {
            out.insert(pair.to_string(), Value::Bool(true));
        }
    }
    Value::Object(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_audit_redacts_secrets_truncates_payloads_and_rotates() {
        let tmp = std::env::temp_dir().join(format!(
            "ouranix_audit_test_{}_{}",
            std::process::id(),
            now_unix_ms()
        ));
        let _ = fs::remove_dir_all(&tmp);
        let log_path = tmp.join("audit.jsonl");

        // Small rotation cap (4 KiB minimum) so we can exercise rotation deterministically.
        let logger = AuditLogger::with_max_bytes(Some(log_path.clone()), 4096);
        let big_str = "A".repeat(500);
        let raw_args = json!({
            "world_id": "demo",
            "auth_token": "super-secret-value-123",
            "nested": {
                "api_key": "sk-live-secret",
                "block": "stone_bricks"
            },
            "blob": big_str,
            "blocks": (0..50).collect::<Vec<i32>>()
        });
        let summary = summarize_args_redacted(&raw_args);
        assert_eq!(summary["auth_token"], json!("[REDACTED]"));
        assert_eq!(summary["nested"]["api_key"], json!("[REDACTED]"));
        assert_eq!(summary["nested"]["block"], json!("stone_bricks"));
        assert!(summary["blob"].as_str().unwrap().contains("500 chars"));
        assert_eq!(summary["blocks"], json!("[50 items]"));

        // Sanitized query string must redact `?token=...` while keeping harmless params
        let q_sum = sanitize_query_for_audit(Some("world=w1&token=my_secret_tok&profile=weak"));
        assert_eq!(q_sum["world"], json!("w1"));
        assert_eq!(q_sum["token"], json!("[REDACTED]"));
        assert_eq!(q_sum["profile"], json!("weak"));

        // Write enough records to trigger rotation to audit.jsonl.1
        for i in 0..40 {
            logger.record(AuditRecord {
                ts_unix_ms: now_unix_ms(),
                channel: "mcp",
                actor: format!("agent-{}", i),
                world_id: Some("demo".to_string()),
                op: "ouranix_fill_box".to_string(),
                profile: Some("full".to_string()),
                status: "ok",
                duration_ms: i,
                args_summary: summary.clone(),
                error: None,
                ..Default::default()
            });
        }

        let content = fs::read_to_string(&log_path).unwrap();
        assert!(
            !content.contains("super-secret-value-123"),
            "Secrets must NEVER appear in audit.jsonl"
        );
        assert!(
            !content.contains("sk-live-secret"),
            "Nested secrets must NEVER appear in audit.jsonl"
        );
        for line in content.lines() {
            let parsed: Value =
                serde_json::from_str(line).expect("Every line in audit.jsonl must be valid JSON");
            assert_eq!(parsed["channel"], json!("mcp"));
            assert_eq!(parsed["op"], json!("ouranix_fill_box"));
        }
        let rotated = rotated_backup_path(&log_path);
        assert!(
            rotated.is_file(),
            "Expected audit.jsonl.1 rotation file to exist"
        );
        assert_eq!(logger.write_failures(), 0);

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_audit_check_writable_and_failure_counter_on_unwritable_path() {
        let tmp = std::env::temp_dir().join(format!(
            "ouranix_audit_unwritable_{}_{}",
            std::process::id(),
            now_unix_ms()
        ));
        let _ = fs::remove_dir_all(&tmp);
        // Pointing audit log path at an existing directory guarantees open(create+append) fails on all OSes.
        let dir_as_file = tmp.join("audit_is_dir");
        fs::create_dir_all(&dir_as_file).unwrap();

        let bad_logger = AuditLogger::new(dir_as_file);
        assert!(
            bad_logger.check_writable().is_err(),
            "check_writable() must fail when target path is not writable"
        );
        for _ in 0..3 {
            bad_logger.record(AuditRecord {
                ts_unix_ms: now_unix_ms(),
                channel: "tcp",
                actor: "127.0.0.1:9999".to_string(),
                world_id: None,
                op: "status".to_string(),
                profile: Some("weak".to_string()),
                status: "ok",
                duration_ms: 1,
                args_summary: Value::Null,
                error: None,
                ..Default::default()
            });
        }
        assert_eq!(
            bad_logger.write_failures(),
            3,
            "Every failed audit write must increment write_failures counter"
        );

        let good_logger = AuditLogger::new(tmp.join("good_audit.jsonl"));
        assert!(good_logger.check_writable().is_ok());
        assert_eq!(good_logger.write_failures(), 0);

        let _ = fs::remove_dir_all(&tmp);
    }
}
