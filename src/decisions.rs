//! Dual-end interactive design-choice (`Decision`) protocol & registry (`src/decisions.rs`).
//!
//! Bridges Ouranix Studio (3D viewport + Variant Dock + Decision Tray) and any AI Agent harness
//! (MCP / Pure-TCP / chat) via a single idempotent `Decision` object:
//! - One decision has one `id`, two entry points (Studio UI & Agent chat), and strict **first-wins**
//!   idempotency so answering from one side never double-commits from the other.
//! - Non-blocking creation (`create`) + zero-busy-wait chunked wait (`await_decision`, capped at 120s).
//! - Records human-choice vs audit-recommendation divergence into `<data_dir>/decision_choices.jsonl`
//!   so real human preference data is preserved without letting audit scores override human judgment.

use crate::variants::VariantAuditSnapshot;
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::sync::Notify;

static NEXT_DECISION_SEQ: AtomicU64 = AtomicU64::new(1);

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis().min(u64::MAX as u128) as u64)
        .unwrap_or(0)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DecisionOption {
    /// 1-based display & keyboard index (`1..=4`)
    pub index: usize,
    pub variant_id: String,
    pub label: String,
    #[serde(default)]
    pub axis: String,
    #[serde(default)]
    pub axis_value: String,
    #[serde(default)]
    pub note: String,
    /// Full base64 dataURL for Studio UI; stripped from MCP compact receipts
    #[serde(default)]
    pub thumbnail: String,
    #[serde(default)]
    pub audit: Option<VariantAuditSnapshot>,
}

impl DecisionOption {
    pub fn compact_json(&self) -> Value {
        json!({
            "index": self.index,
            "variant_id": self.variant_id,
            "label": self.label,
            "axis": self.axis,
            "axis_value": self.axis_value,
            "note": self.note,
            "has_thumbnail": !self.thumbnail.is_empty(),
            "audit": self.audit,
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DecisionRecord {
    pub id: String,
    pub world_id: String,
    #[serde(default)]
    pub group: String,
    pub prompt: String,
    #[serde(default)]
    pub bounds: Option<[i32; 6]>,
    pub options: Vec<DecisionOption>,
    #[serde(default)]
    pub recommended_variant_id: Option<String>,
    #[serde(default)]
    pub allow_multi: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub round: Option<u32>,
    pub created_at: u64,
    #[serde(default)]
    pub created_at_ms: u64,
    /// `"pending"` | `"answered"` | `"cancelled"`
    pub status: String,
    #[serde(default)]
    pub chosen_index: Option<usize>,
    #[serde(default)]
    pub chosen_variant_id: Option<String>,
    /// `"human_studio"` | `"human_chat"` | `"agent"`
    #[serde(default)]
    pub chosen_by: Option<String>,
    #[serde(default)]
    pub reason: Option<String>,
    #[serde(default)]
    pub answered_at: Option<u64>,
    #[serde(default)]
    pub answered_at_ms: Option<u64>,
    #[serde(default)]
    pub audit_after: Option<Value>,
    #[serde(default)]
    pub diverged_from_audit: Option<bool>,
}

impl DecisionRecord {
    /// Compact JSON payload for MCP / Pure-TCP Agent receipts (never embeds raw base64 thumbnails).
    pub fn compact_json(&self, port: u16) -> Value {
        let studio_url = format!(
            "http://127.0.0.1:{}/?world={}&decision={}",
            port, self.world_id, self.id
        );
        json!({
            "id": self.id,
            "world_id": self.world_id,
            "group": self.group,
            "prompt": self.prompt,
            "bounds": self.bounds,
            "status": self.status,
            "studio_url": studio_url,
            "recommended_variant_id": self.recommended_variant_id,
            "allow_multi": self.allow_multi,
            "task_id": self.task_id,
            "agent_id": self.agent_id,
            "model": self.model,
            "round": self.round,
            "options": self.options.iter().map(|o| o.compact_json()).collect::<Vec<_>>(),
            "chosen_index": self.chosen_index,
            "chosen_variant_id": self.chosen_variant_id,
            "chosen_by": self.chosen_by,
            "reason": self.reason,
            "diverged_from_audit": self.diverged_from_audit,
            "audit_after": self.audit_after,
            "created_at": self.created_at,
            "answered_at": self.answered_at,
        })
    }
}

#[derive(Debug, Clone)]
pub struct CreateDecisionSpec {
    pub world_id: String,
    pub group: String,
    pub prompt: String,
    pub bounds: Option<[i32; 6]>,
    pub options: Vec<DecisionOption>,
    pub recommended_variant_id: Option<String>,
    pub allow_multi: bool,
    pub task_id: Option<String>,
    pub agent_id: Option<String>,
    pub model: Option<String>,
    pub round: Option<u32>,
}

#[derive(Debug, Clone)]
pub enum DecisionError {
    NotFound(String),
    AlreadyAnswered {
        id: String,
        chosen_variant_id: Option<String>,
        chosen_by: Option<String>,
    },
    Cancelled(String),
    InvalidOption(String),
}

impl DecisionError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::NotFound(_) => "DECISION_NOT_FOUND",
            Self::AlreadyAnswered { .. } => "DECISION_ALREADY_ANSWERED",
            Self::Cancelled(_) => "DECISION_CANCELLED",
            Self::InvalidOption(_) => "INVALID_PARAM_TYPE",
        }
    }

    pub fn message(&self) -> String {
        match self {
            Self::NotFound(id) => format!("Decision '{}' not found", id),
            Self::AlreadyAnswered {
                id,
                chosen_variant_id,
                chosen_by,
            } => format!(
                "Decision '{}' was already answered by '{}' (variant '{}'); duplicate commit rejected.",
                id,
                chosen_by.as_deref().unwrap_or("unknown"),
                chosen_variant_id.as_deref().unwrap_or("unknown")
            ),
            Self::Cancelled(id) => format!("Decision '{}' was already cancelled", id),
            Self::InvalidOption(msg) => msg.clone(),
        }
    }
}

pub struct DecisionRegistry {
    inner: RwLock<HashMap<String, DecisionRecord>>,
    notify: Arc<Notify>,
    telemetry_path: PathBuf,
}

impl DecisionRegistry {
    pub fn new(data_dir: PathBuf) -> Self {
        Self {
            inner: RwLock::new(HashMap::new()),
            notify: Arc::new(Notify::new()),
            telemetry_path: data_dir.join("decision_choices.jsonl"),
        }
    }

    pub fn telemetry_path(&self) -> &std::path::Path {
        &self.telemetry_path
    }

    pub fn create(&self, spec: CreateDecisionSpec) -> Result<DecisionRecord, String> {
        if spec.options.is_empty() {
            return Err("Decision requires at least 1 variant option".to_string());
        }
        let ts = now_unix();
        let ts_ms = now_unix_ms();
        let seq = NEXT_DECISION_SEQ.fetch_add(1, Ordering::Relaxed);
        let id = format!("dec-{:x}-{:x}", ts & 0xFFFFF, seq);
        let mut opts = spec.options;
        for (i, o) in opts.iter_mut().enumerate() {
            o.index = i + 1;
        }
        let rec = DecisionRecord {
            id: id.clone(),
            world_id: spec.world_id,
            group: spec.group,
            prompt: if spec.prompt.trim().is_empty() {
                "请选择更符合预期的建筑方案".to_string()
            } else {
                spec.prompt.trim().to_string()
            },
            bounds: spec.bounds,
            options: opts,
            recommended_variant_id: spec.recommended_variant_id,
            allow_multi: spec.allow_multi,
            task_id: spec.task_id,
            agent_id: spec.agent_id,
            model: spec.model,
            round: spec.round,
            created_at: ts,
            created_at_ms: ts_ms,
            status: "pending".to_string(),
            chosen_index: None,
            chosen_variant_id: None,
            chosen_by: None,
            reason: None,
            answered_at: None,
            answered_at_ms: None,
            audit_after: None,
            diverged_from_audit: None,
        };

        let mut g = self.inner.write();
        // Bound registry RAM to 128 recent decisions (evict oldest non-pending first)
        while g.len() >= 128 {
            let victim = g
                .values()
                .filter(|d| d.status != "pending")
                .min_by_key(|d| d.created_at)
                .or_else(|| g.values().min_by_key(|d| d.created_at))
                .map(|d| d.id.clone());
            if let Some(vid) = victim {
                g.remove(&vid);
            } else {
                break;
            }
        }
        g.insert(id, rec.clone());
        Ok(rec)
    }

    pub fn get(&self, id: &str) -> Option<DecisionRecord> {
        self.inner.read().get(id).cloned()
    }

    pub fn list_pending(&self, world_id: Option<&str>) -> Vec<DecisionRecord> {
        let mut out: Vec<DecisionRecord> = self
            .inner
            .read()
            .values()
            .filter(|d| d.status == "pending" && world_id.is_none_or(|w| d.world_id == w))
            .cloned()
            .collect();
        out.sort_by_key(|d| d.created_at);
        out
    }

    pub fn list_all(&self, world_id: Option<&str>) -> Vec<DecisionRecord> {
        let mut out: Vec<DecisionRecord> = self
            .inner
            .read()
            .values()
            .filter(|d| world_id.is_none_or(|w| d.world_id == w))
            .cloned()
            .collect();
        out.sort_by_key(|a| std::cmp::Reverse(a.created_at));
        out
    }

    /// Atomically claim and mark a pending decision as `"answered"` (strict first-wins!).
    /// Returns `(world_id, chosen_option, updated_record)` so the caller can commit the variant.
    /// If the subsequent world commit fails, call `rollback_to_pending(id)` to restore pending state.
    pub fn claim_answer(
        &self,
        id: &str,
        choice_index: Option<usize>,
        variant_id: Option<&str>,
        by: &str,
        reason: Option<String>,
    ) -> Result<(String, DecisionOption, DecisionRecord), DecisionError> {
        let mut g = self.inner.write();
        let Some(rec) = g.get_mut(id) else {
            return Err(DecisionError::NotFound(id.to_string()));
        };
        if rec.status == "answered" {
            return Err(DecisionError::AlreadyAnswered {
                id: rec.id.clone(),
                chosen_variant_id: rec.chosen_variant_id.clone(),
                chosen_by: rec.chosen_by.clone(),
            });
        }
        if rec.status == "cancelled" {
            return Err(DecisionError::Cancelled(rec.id.clone()));
        }

        let chosen = if let Some(vid) = variant_id.filter(|s| !s.trim().is_empty()) {
            rec.options.iter().find(|o| o.variant_id == vid).cloned()
        } else if let Some(idx) = choice_index {
            rec.options.iter().find(|o| o.index == idx).cloned()
        } else {
            None
        };
        let Some(opt) = chosen else {
            return Err(DecisionError::InvalidOption(format!(
                "Choice did not match any option in decision '{}' (pass 1-based choice 1..={} or valid variant_id)",
                id,
                rec.options.len()
            )));
        };

        let clean_by = if by.trim().is_empty() {
            "human_studio".to_string()
        } else {
            by.trim().to_string()
        };
        let clean_reason = reason
            .map(|r| r.trim().chars().take(240).collect::<String>())
            .filter(|r| !r.is_empty());
        let diverged = rec
            .recommended_variant_id
            .as_deref()
            .map(|r| r != opt.variant_id);

        rec.status = "answered".to_string();
        rec.chosen_index = Some(opt.index);
        rec.chosen_variant_id = Some(opt.variant_id.clone());
        rec.chosen_by = Some(clean_by);
        rec.reason = clean_reason;
        rec.answered_at = Some(now_unix());
        rec.answered_at_ms = Some(now_unix_ms());
        rec.diverged_from_audit = diverged;

        Ok((rec.world_id.clone(), opt, rec.clone()))
    }

    pub fn rollback_to_pending(&self, id: &str) {
        let mut g = self.inner.write();
        if let Some(rec) = g.get_mut(id) {
            rec.status = "pending".to_string();
            rec.chosen_index = None;
            rec.chosen_variant_id = None;
            rec.chosen_by = None;
            rec.reason = None;
            rec.answered_at = None;
            rec.answered_at_ms = None;
            rec.audit_after = None;
            rec.diverged_from_audit = None;
        }
    }

    /// Attach post-commit audit snapshot, record human-vs-audit preference telemetry, and wake awaiters.
    pub fn finalize_answer(&self, id: &str, audit_after: Value) -> Option<DecisionRecord> {
        let updated = {
            let mut g = self.inner.write();
            let rec = g.get_mut(id)?;
            rec.audit_after = Some(audit_after);
            rec.clone()
        };
        self.append_telemetry(&updated);
        self.notify.notify_waiters();
        Some(updated)
    }

    pub fn cancel(&self, id: &str) -> Result<DecisionRecord, DecisionError> {
        let updated = {
            let mut g = self.inner.write();
            let Some(rec) = g.get_mut(id) else {
                return Err(DecisionError::NotFound(id.to_string()));
            };
            if rec.status == "answered" {
                return Err(DecisionError::AlreadyAnswered {
                    id: rec.id.clone(),
                    chosen_variant_id: rec.chosen_variant_id.clone(),
                    chosen_by: rec.chosen_by.clone(),
                });
            }
            rec.status = "cancelled".to_string();
            rec.clone()
        };
        self.notify.notify_waiters();
        Ok(updated)
    }

    /// Zero-busy-wait chunked await (capped at 120s so MCP clients never time out or hang).
    pub async fn await_decision(&self, id: &str, timeout_ms: u64) -> Option<DecisionRecord> {
        let clamped_ms = timeout_ms.clamp(200, 120_000);
        let deadline = tokio::time::Instant::now() + Duration::from_millis(clamped_ms);
        loop {
            let notified = self.notify.notified();
            let rec = self.get(id)?;
            if rec.status != "pending" {
                return Some(rec);
            }
            if tokio::time::timeout_at(deadline, notified).await.is_err() {
                return self.get(id);
            }
        }
    }

    fn append_telemetry(&self, rec: &DecisionRecord) {
        if let Some(parent) = self.telemetry_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let answered_ms = rec.answered_at_ms.unwrap_or_else(now_unix_ms);
        let created_ms = if rec.created_at_ms > 0 {
            rec.created_at_ms
        } else {
            rec.created_at.saturating_mul(1000)
        };
        let latency_ms = answered_ms.saturating_sub(created_ms);
        let chosen_opt = rec
            .chosen_variant_id
            .as_deref()
            .and_then(|cid| rec.options.iter().find(|o| o.variant_id == cid));
        let compact_options: Vec<Value> = rec
            .options
            .iter()
            .map(|o| {
                json!({
                    "index": o.index,
                    "variant_id": o.variant_id,
                    "label": o.label,
                    "axis": o.axis,
                    "axis_value": o.axis_value,
                    "note": o.note,
                    "audit": o.audit,
                })
            })
            .collect();
        let audit_after_verdict = rec
            .audit_after
            .as_ref()
            .and_then(|v| v.get("verdict"))
            .and_then(|v| v.as_str());

        let line = json!({
            "schema_version": 2,
            "ts": rec.answered_at.unwrap_or_else(now_unix),
            "created_at_ms": created_ms,
            "answered_at_ms": answered_ms,
            "latency_ms": latency_ms,
            "decision_id": rec.id,
            "world_id": rec.world_id,
            "group": rec.group,
            "task_id": rec.task_id,
            "agent_id": rec.agent_id,
            "model": rec.model,
            "round": rec.round,
            "prompt": rec.prompt,
            "option_count": rec.options.len(),
            "chosen_index": rec.chosen_index,
            "chosen_variant_id": rec.chosen_variant_id,
            "chosen_label": chosen_opt.map(|o| o.label.as_str()),
            "chosen_axis": chosen_opt.map(|o| o.axis.as_str()),
            "chosen_axis_value": chosen_opt.map(|o| o.axis_value.as_str()),
            "chosen_blocking_count": chosen_opt.and_then(|o| o.audit.as_ref()).map(|a| a.blocking_count),
            "chosen_advisory_count": chosen_opt.and_then(|o| o.audit.as_ref()).map(|a| a.advisory_count),
            "recommended_variant_id": rec.recommended_variant_id,
            "diverged_from_audit": rec.diverged_from_audit,
            "chosen_by": rec.chosen_by,
            "reason": rec.reason,
            "audit_after_verdict": audit_after_verdict,
            "options": compact_options,
        });
        if let Ok(mut f) = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.telemetry_path)
        {
            let _ = writeln!(f, "{}", line);
        }
    }

    /// Read and aggregate `decision_choices.jsonl` preference telemetry (backward compatible with v1 & v2 lines).
    pub fn read_choice_telemetry(
        &self,
        task_id: Option<&str>,
        agent_id: Option<&str>,
        limit: usize,
    ) -> (Value, Vec<Value>) {
        let mut entries: Vec<Value> = Vec::new();
        if let Ok(raw) = std::fs::read_to_string(&self.telemetry_path) {
            for line in raw.lines() {
                let t = line.trim();
                if t.is_empty() {
                    continue;
                }
                let Ok(val) = serde_json::from_str::<Value>(t) else {
                    continue;
                };
                if let Some(tid) = task_id
                    && val.get("task_id").and_then(|x| x.as_str()) != Some(tid)
                {
                    continue;
                }
                if let Some(aid) = agent_id
                    && val.get("agent_id").and_then(|x| x.as_str()) != Some(aid)
                {
                    continue;
                }
                entries.push(val);
            }
        }

        let mut total_decisions = 0usize;
        let mut human_decisions = 0usize;
        let mut pairwise_pairs = 0usize;
        let mut audit_compared = 0usize;
        let mut diverged_count = 0usize;
        let mut by_axis: HashMap<String, (usize, usize)> = HashMap::new(); // (total, diverged)

        for e in &entries {
            total_decisions += 1;
            let by = e.get("chosen_by").and_then(|v| v.as_str()).unwrap_or("");
            if by.starts_with("human") {
                human_decisions += 1;
            }
            let opt_cnt = e
                .get("options")
                .and_then(|v| v.as_array())
                .map(|a| a.len())
                .or_else(|| {
                    e.get("option_count")
                        .and_then(|v| v.as_u64())
                        .map(|n| n as usize)
                })
                .unwrap_or(0);
            if opt_cnt >= 2 {
                pairwise_pairs += opt_cnt - 1;
            }
            let axis = e
                .get("chosen_axis")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .unwrap_or("unspecified")
                .to_string();
            let slot = by_axis.entry(axis).or_insert((0, 0));
            slot.0 += 1;
            if let Some(div) = e.get("diverged_from_audit").and_then(|v| v.as_bool()) {
                audit_compared += 1;
                if div {
                    diverged_count += 1;
                    slot.1 += 1;
                }
            }
        }

        let divergence_rate = if audit_compared > 0 {
            Some(((diverged_count as f64 / audit_compared as f64) * 10000.0).round() / 10000.0)
        } else {
            None
        };
        let agreement_rate = divergence_rate.map(|d| ((1.0 - d) * 10000.0).round() / 10000.0);

        let mut axis_map = serde_json::Map::new();
        let mut axis_keys: Vec<String> = by_axis.keys().cloned().collect();
        axis_keys.sort();
        for k in axis_keys {
            if let Some(&(tot, div)) = by_axis.get(&k) {
                axis_map.insert(
                    k,
                    json!({
                        "total": tot,
                        "diverged": div,
                        "divergence_rate": if tot > 0 { ((div as f64 / tot as f64) * 10000.0).round() / 10000.0 } else { 0.0 },
                    }),
                );
            }
        }

        let cap = limit.clamp(1, 2000);
        let tail_start = entries.len().saturating_sub(cap);
        let returned_entries = entries[tail_start..].to_vec();

        let summary = json!({
            "total_decisions": total_decisions,
            "human_decisions": human_decisions,
            "pairwise_pairs": pairwise_pairs,
            "audit_compared": audit_compared,
            "diverged_count": diverged_count,
            "divergence_rate": divergence_rate,
            "agreement_rate": agreement_rate,
            "by_axis": axis_map,
            "returned_entries": returned_entries.len(),
        });
        (summary, returned_entries)
    }
}

// ============================================================================
// Shared Async Orchestration (HTTP API + MCP `ouranix_design_choice` + Pure-TCP)
// ============================================================================

/// Execute `draft` action off-lock on a world clone, insert variants, and broadcast `variants_updated`.
pub async fn run_draft_variants(
    state: Arc<crate::server::AppState>,
    req: crate::variants::DraftVariantsReq,
    arg_world: Option<&str>,
) -> Result<(Value, Vec<(String, String)>), String> {
    let wid = req.world_id.as_deref().or(arg_world);
    let wf = state.workflows.get_or_create(wid, None);
    let base_world = wf.world.read().clone_for_studio(false);
    let req_c = req.clone();
    let drafted = tokio::task::spawn_blocking(move || {
        crate::variants::draft_variants_on_snapshot(&base_world, &req_c)
    })
    .await
    .map_err(|e| format!("Variant drafting worker error: {}", e))??;

    let thumbs: Vec<(String, String)> = drafted
        .variants
        .iter()
        .filter(|v| !v.thumbnail.is_empty())
        .map(|v| (v.name.clone(), v.thumbnail.clone()))
        .collect();

    let preview_id = drafted
        .variants
        .iter()
        .find(|v| v.audit.as_ref().map(|a| a.blocking_count).unwrap_or(0) == 0)
        .or_else(|| drafted.variants.first())
        .map(|v| v.id.clone());
    let compact_list: Vec<Value> = drafted
        .variants
        .iter()
        .map(|v| v.compact_json(None))
        .collect();

    let group = drafted.group.clone();
    let bounds = drafted.bounds;
    let elapsed_ms = drafted.elapsed_ms;
    let apply_rec = req.apply_recommended;

    let (all_variants_ui, applied_dirty) = {
        let mut w = wf.world.write();
        let _ = crate::variants::insert_drafted_variants(&mut w, drafted.variants);
        let dirty = if apply_rec
            && let Some(ref pid) = preview_id
            && let Ok((_, d)) = crate::variants::apply_variant(&mut w, pid)
        {
            d
        } else {
            std::collections::HashSet::new()
        };
        (crate::variants::list_variants(&w), dirty)
    };

    if !applied_dirty.is_empty() {
        crate::server::broadcast_workflow_dirty(
            &state,
            &wf,
            applied_dirty,
            &format!("预览设计分支 ({})", group),
        );
    }
    let _ = wf.tx_ws.send(crate::server::WsEvent::Text(
        json!({
            "type": "variants_updated",
            "world_id": wf.id,
            "variants": all_variants_ui,
        })
        .to_string(),
    ));

    let payload = json!({
        "ok": true,
        "action": "draft",
        "world_id": wf.id,
        "group": group,
        "bounds": bounds,
        "count": compact_list.len(),
        "elapsed_ms": elapsed_ms,
        "variants": compact_list,
    });
    Ok((payload, thumbs))
}

/// Create a non-blocking `Decision` from drafted variants, broadcast to Studio, and report WS fallback status.
pub fn run_ask_decision(
    state: &crate::server::AppState,
    args: &Value,
    arg_world: Option<&str>,
) -> Result<(DecisionRecord, Value), String> {
    let wid = args.get("world_id").and_then(|v| v.as_str()).or(arg_world);
    let wf = state.workflows.get_or_create(wid, None);
    let prompt = args
        .get("prompt")
        .and_then(|v| v.as_str())
        .unwrap_or("请在 3D 视口对比以下方案并选择你偏好的方向")
        .to_string();
    let allow_multi = args
        .get("allow_multi")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let req_group = args
        .get("group")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let req_ids: Vec<String> = args
        .get("variant_ids")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|x| x.as_str().map(|s| s.trim().to_string()))
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default();

    let (chosen_vars, eff_group) = {
        let w = wf.world.read();
        if w.variants.is_empty() {
            return Err("当前世界暂无已生成的设计方案分支，请先调用 `action=\"draft\"` 生成 2–4 个候选方案。".to_string());
        }
        if !req_ids.is_empty() {
            let mut picked = Vec::new();
            for id in &req_ids {
                if let Some(v) = w.variants.iter().find(|x| &x.id == id) {
                    picked.push(v.clone());
                }
            }
            if picked.is_empty() {
                return Err(format!("未找到指定的 variant_ids: {:?}", req_ids));
            }
            let g = req_group.unwrap_or_else(|| picked[0].group.clone());
            (picked, g)
        } else {
            let target_group = req_group.unwrap_or_else(|| {
                w.variants
                    .last()
                    .map(|v| v.group.clone())
                    .unwrap_or_default()
            });
            let picked: Vec<crate::variants::DesignVariant> = w
                .variants
                .iter()
                .filter(|v| v.group == target_group)
                .cloned()
                .collect();
            if picked.is_empty() {
                return Err(format!("分组 '{}' 下没有候选方案分支", target_group));
            }
            (picked, target_group)
        }
    };

    let mut union_b: Option<[i32; 6]> = None;
    let mut options: Vec<DecisionOption> = Vec::with_capacity(chosen_vars.len());
    for (i, v) in chosen_vars.iter().enumerate() {
        union_b = Some(match union_b {
            Some(u) => [
                u[0].min(v.bounds[0]),
                u[1].min(v.bounds[1]),
                u[2].min(v.bounds[2]),
                u[3].max(v.bounds[3]),
                u[4].max(v.bounds[4]),
                u[5].max(v.bounds[5]),
            ],
            None => v.bounds,
        });
        options.push(DecisionOption {
            index: i + 1,
            variant_id: v.id.clone(),
            label: v.name.clone(),
            axis: v.axis.clone(),
            axis_value: v.axis_value.clone(),
            note: v.note.clone(),
            thumbnail: v.thumbnail.clone(),
            audit: v.audit.clone(),
        });
    }

    // Neutral side-by-side presentation: omit opaque audit recommendation so humans pick visually.
    let recommended_variant_id = None;

    let task_id = args
        .get("task_id")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let agent_id = args
        .get("agent_id")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let model = args
        .get("model")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let round = args
        .get("round")
        .and_then(|v| v.as_u64())
        .map(|n| n.min(u32::MAX as u64) as u32);

    let rec = state.workflows.decisions.create(CreateDecisionSpec {
        world_id: wf.id.clone(),
        group: eff_group,
        prompt,
        bounds: union_b,
        options,
        recommended_variant_id,
        allow_multi,
        task_id,
        agent_id,
        model,
        round,
    })?;

    let ws_clients = wf
        .tx_ws
        .receiver_count()
        .max(state.workflows.tx_global.receiver_count());
    let fallback = ws_clients == 0;

    let ws_msg = json!({
        "type": "decision_created",
        "world_id": wf.id,
        "decision": rec,
    })
    .to_string();
    let _ = wf.tx_ws.send(crate::server::WsEvent::Text(ws_msg.clone()));
    let _ = state.workflows.tx_global.send(ws_msg);

    let compact = rec.compact_json(state.port);
    let studio_url = compact["studio_url"].as_str().unwrap_or("").to_string();
    let fallback_hint = if fallback {
        format!(
            "No Studio browser WS client is connected right now (ws_clients=0). Present the numbered options and their objective trade-offs to the user in chat alongside {}, then call `ouranix_design_choice(action=\"answer\", decision_id=\"{}\", choice=<1..N>, by=\"human_chat\")` once the user replies.",
            studio_url, rec.id
        )
    } else {
        format!(
            "Decision tray pushed live to {} connected Studio viewport(s). Share {} with the user and call `ouranix_design_choice(action=\"await\", decision_id=\"{}\", timeout_ms=45000)` to receive their choice.",
            ws_clients, studio_url, rec.id
        )
    };

    let resp = json!({
        "ok": true,
        "action": "ask",
        "decision_id": rec.id,
        "status": rec.status,
        "world_id": wf.id,
        "studio_url": studio_url,
        "ws_clients": ws_clients,
        "fallback": fallback,
        "fallback_hint": fallback_hint,
        "decision": compact,
    });
    Ok((rec, resp))
}

/// Generate a one-time 256-bit hex approval token bound to `(decision_id, world_revision)`
/// using OS CSPRNG entropy (`RandomState` draws fresh OS randomness per round).
fn mint_one_time_approval_token(decision_id: &str, world_revision: u64) -> String {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    use std::time::{SystemTime, UNIX_EPOCH};

    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let pid = std::process::id();
    let mut out = String::with_capacity(68);
    out.push_str("apr_");
    for round in 0u64..4 {
        let mut h = RandomState::new().build_hasher();
        h.write_u64(round);
        h.write_u128(nanos);
        h.write_u32(pid);
        h.write_u64(world_revision);
        h.write(decision_id.as_bytes());
        out.push_str(&format!("{:016x}", h.finish()));
    }
    out
}

/// Constant-time byte comparison to prevent timing side channels on one-time approval tokens.
fn ct_eq_str(a: &str, b: &str) -> bool {
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    if ab.len() != bb.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in ab.iter().zip(bb.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Answer a pending decision idempotently (first-wins), atomically commit the chosen variant
/// (or mint a Studio one-time `approval_token` for a human-approved audit appeal), run mandatory
/// post-merge `audit_craft`, broadcast WS updates, and wake any awaiting Agent.
///
/// SECURITY: `audit_appeal:approve` MUST ONLY be accepted when `from_studio_ui == true`
/// (i.e. via the Studio HTTP browser endpoint `POST /api/decisions/:id/answer`), never from MCP
/// tool calls (`ouranix_design_choice(action="answer")`), preventing agent self-approval.
#[allow(clippy::too_many_arguments)]
pub async fn run_answer_decision(
    state: Arc<crate::server::AppState>,
    decision_id: &str,
    choice_index: Option<usize>,
    variant_id: Option<&str>,
    by: &str,
    reason: Option<String>,
    prune_others: bool,
    from_studio_ui: bool,
) -> Result<(DecisionRecord, Value), DecisionError> {
    let (wid, opt, _claimed) = state.workflows.decisions.claim_answer(
        decision_id,
        choice_index,
        variant_id,
        by,
        reason.clone(),
    )?;

    let wf = state.workflows.get_or_create(Some(&wid), None);

    // Special branch: Human-gated false-positive audit appeal (`audit_appeal:approve` / `audit_appeal:reject`).
    if opt.variant_id == "audit_appeal:approve" || opt.variant_id == "audit_appeal:reject" {
        let approve = opt.variant_id == "audit_appeal:approve";
        if approve && !from_studio_ui {
            state.workflows.decisions.rollback_to_pending(decision_id);
            return Err(DecisionError::InvalidOption(
                "STUDIO_HUMAN_APPROVAL_REQUIRED: blocking audit appeals cannot be approved via MCP tool calls. A human reviewer must inspect the multiview renders and click Approve in Ouranix Studio to mint a one-time approval_token bound to (decision_id, world_revision).".into(),
            ));
        }
        let wf_b = wf.clone();
        let dec_id_owned = decision_id.to_string();
        let by_owned = by.to_string();
        let reviewer_note = reason.unwrap_or_default();
        let appeal_res = tokio::task::spawn_blocking(move || {
            let mut w = wf_b.world.write();
            let pending = w.pending_audit_appeal.clone();
            if approve {
                let Some(mut p) = pending.filter(|p| p.decision_id == dec_id_owned) else {
                    return Err(format!(
                        "Pending audit appeal '{}' not found on world '{}'",
                        dec_id_owned, wf_b.id
                    ));
                };
                if p.token_consumed {
                    return Err("APPROVAL_TOKEN_CONSUMED: appeal has already been resolved.".into());
                }
                if w.revision != p.world_revision {
                    return Err(format!(
                        "REVISION_CONFLICT: world edited after appeal submission (appeal_rev={}, current_rev={}); re-render multiview evidence and submit a new appeal.",
                        p.world_revision, w.revision
                    ));
                }
                let token = mint_one_time_approval_token(&p.decision_id, w.revision);
                p.approval_token = Some(token.clone());
                p.approved_by_studio_actor = Some(by_owned);
                p.studio_reviewer_note = Some(reviewer_note);
                p.token_consumed = false;
                let rev = p.world_revision;
                let codes = p.appealed_codes.clone();
                w.pending_audit_appeal = Some(p);
                Ok::<Option<(String, u64, Vec<String>)>, String>(Some((token, rev, codes)))
            } else {
                if pending
                    .as_ref()
                    .is_some_and(|p| p.decision_id == dec_id_owned)
                {
                    w.pending_audit_appeal = None;
                }
                Ok(None)
            }
        })
        .await
        .map_err(|e| {
            state.workflows.decisions.rollback_to_pending(decision_id);
            DecisionError::InvalidOption(format!("Appeal worker error: {}", e))
        })?;

        let issued_token = match appeal_res {
            Ok(t) => t,
            Err(e) => {
                state.workflows.decisions.rollback_to_pending(decision_id);
                return Err(DecisionError::InvalidOption(e));
            }
        };

        let meta_after = if let Some((ref tok, rev, ref codes)) = issued_token {
            json!({
                "status": "approval_token_issued",
                "decision_id": decision_id,
                "world_revision": rev,
                "appealed_codes": codes,
                "approval_token": tok,
                "one_time": true,
                "next_step": format!(
                    "Redeem this one-time token via `ouranix_inspect_region(mode=\"appeal_audit\", action=\"resolve\", decision_id=\"{}\", decision=\"approve\", approval_token=\"{}\")` before any further edits.",
                    decision_id, tok
                )
            })
        } else {
            json!({
                "status": "appeal_rejected",
                "decision_id": decision_id,
            })
        };

        let final_rec = state
            .workflows
            .decisions
            .finalize_answer(decision_id, meta_after.clone())
            .ok_or_else(|| DecisionError::NotFound(decision_id.to_string()))?;

        let answered_msg = json!({
            "type": "decision_answered",
            "world_id": wf.id,
            "decision": final_rec.compact_json(state.port),
            "approval_token_issued": issued_token.is_some(),
        })
        .to_string();
        let _ = wf
            .tx_ws
            .send(crate::server::WsEvent::Text(answered_msg.clone()));
        let _ = state.workflows.tx_global.send(answered_msg);

        let resp = json!({
            "ok": true,
            "action": if approve { "approval_token_issued" } else { "appeal_rejected" },
            "decision_id": final_rec.id,
            "world_id": wf.id,
            "status": final_rec.status,
            "chosen_by": final_rec.chosen_by,
            "approval_token": issued_token.as_ref().map(|(tok, _, _)| tok.as_str()),
            "world_revision": issued_token.as_ref().map(|(_, rev, _)| *rev),
            "one_time": issued_token.is_some(),
            "decision": final_rec.compact_json(state.port),
        });
        return Ok((final_rec, resp));
    }

    let commit_req = crate::variants::CommitVariantReq {
        world_id: Some(wid.clone()),
        id: opt.variant_id.clone(),
        prune_others,
    };
    // Phase 1: Hold `world.write()` ONLY for the fast (~5-15ms) voxel commit and release it
    // immediately so Studio & MCP readers never stall waiting on the post-merge craft audit!
    let wf_b = wf.clone();
    let commit_res = tokio::task::spawn_blocking(move || {
        let mut w = wf_b.world.write();
        let (summary, dirty, pruned) = crate::variants::commit_variant(&mut w, &commit_req)?;
        Ok::<_, String>((
            summary,
            dirty,
            pruned,
            w.info(),
            w.display_entities.clone(),
            crate::variants::list_variants(&w),
        ))
    })
    .await
    .map_err(|e| {
        state.workflows.decisions.rollback_to_pending(decision_id);
        DecisionError::InvalidOption(format!("Commit worker error: {}", e))
    })?;

    let (summary, dirty, pruned, info, displays, list) = match commit_res {
        Ok(ok) => ok,
        Err(e) => {
            state.workflows.decisions.rollback_to_pending(decision_id);
            return Err(DecisionError::InvalidOption(e));
        }
    };

    // Phase 2: Immediately push committed voxels & variant list to Studio 3D viewport!
    if !dirty.is_empty() {
        crate::server::broadcast_workflow_dirty(
            &state,
            &wf,
            dirty,
            &format!("敲定设计决策方案: {}", summary.name),
        );
    }
    let _ = wf.tx_ws.send(crate::server::WsEvent::Text(
        json!({
            "type": "display_entities_updated",
            "world_id": wf.id,
            "display_entities": displays,
            "info": info,
        })
        .to_string(),
    ));
    let _ = wf.tx_ws.send(crate::server::WsEvent::Text(
        json!({ "type": "variants_updated", "world_id": wf.id, "variants": list }).to_string(),
    ));

    // Phase 3: Run post-merge `audit_craft` under a shared READ lock (zero reader blocking).
    let wf_audit = wf.clone();
    let audit_after = tokio::task::spawn_blocking(move || {
        let w = wf_audit.world.read();
        crate::weak_mode::run_craft_audit(&w, &json!({}))
            .unwrap_or_else(|e| json!({ "verdict": "UNKNOWN", "error": e }))
    })
    .await
    .unwrap_or_else(|e| json!({ "verdict": "UNKNOWN", "error": e.to_string() }));

    let final_rec = state
        .workflows
        .decisions
        .finalize_answer(decision_id, audit_after.clone())
        .ok_or_else(|| DecisionError::NotFound(decision_id.to_string()))?;

    let committed_msg = json!({
        "type": "variant_committed",
        "world_id": wf.id,
        "id": summary.id,
        "name": summary.name,
        "by": final_rec.chosen_by,
        "decision_id": final_rec.id,
        "audit_after": audit_after,
    })
    .to_string();
    let _ = wf.tx_ws.send(crate::server::WsEvent::Text(committed_msg));

    let answered_msg = json!({
        "type": "decision_answered",
        "world_id": wf.id,
        "decision": final_rec.compact_json(state.port),
    })
    .to_string();
    let _ = wf
        .tx_ws
        .send(crate::server::WsEvent::Text(answered_msg.clone()));
    let _ = state.workflows.tx_global.send(answered_msg);

    let resp = json!({
        "ok": true,
        "action": "answer",
        "decision_id": final_rec.id,
        "world_id": wf.id,
        "status": final_rec.status,
        "chosen_index": final_rec.chosen_index,
        "chosen_variant_id": final_rec.chosen_variant_id,
        "chosen_by": final_rec.chosen_by,
        "reason": final_rec.reason,
        "diverged_from_audit": final_rec.diverged_from_audit,
        "pruned": pruned,
        "audit_after": audit_after,
        "decision": final_rec.compact_json(state.port),
    });
    Ok((final_rec, resp))
}

pub fn run_cancel_decision(
    state: &crate::server::AppState,
    decision_id: &str,
) -> Result<(DecisionRecord, Value), DecisionError> {
    let rec = state.workflows.decisions.cancel(decision_id)?;
    let wf = state.workflows.get_or_create(Some(&rec.world_id), None);
    let msg = json!({
        "type": "decision_cancelled",
        "world_id": rec.world_id,
        "decision_id": rec.id,
    })
    .to_string();
    let _ = wf.tx_ws.send(crate::server::WsEvent::Text(msg.clone()));
    let _ = state.workflows.tx_global.send(msg);
    let resp = json!({
        "ok": true,
        "action": "cancel",
        "decision_id": rec.id,
        "status": rec.status,
    });
    Ok((rec, resp))
}

/// Validate that a model appealing a suspected false-positive audit gate actually produced
/// and inspected real multi-view PNG renders (`>= 2` distinct PNG files OR `>= 1` multiview
/// contact sheet PNG whose name contains `multiscale`/`turnaround`/`ortho`/`multiview`/`views`).
/// Returns `(canonical_paths, thumbnails_data_urls)`.
pub fn validate_multiview_evidence(paths: &[String]) -> Result<(Vec<String>, Vec<String>), String> {
    use base64::Engine as _;
    let mut valid_paths: Vec<String> = Vec::new();
    let mut thumbnails: Vec<String> = Vec::new();
    let mut has_multiview_sheet = false;
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();

    for raw in paths {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        let p = std::path::Path::new(trimmed);
        if !p.is_file() {
            return Err(format!(
                "INSUFFICIENT_MULTIVIEW_EVIDENCE: evidence view not found on disk: '{}'",
                trimmed
            ));
        }
        let meta = std::fs::metadata(p).map_err(|e| {
            format!(
                "INSUFFICIENT_MULTIVIEW_EVIDENCE: failed to stat '{}': {}",
                trimmed, e
            )
        })?;
        if meta.len() < 128 || meta.len() > 16 * 1024 * 1024 {
            return Err(format!(
                "INSUFFICIENT_MULTIVIEW_EVIDENCE: evidence view '{}' has invalid size ({} bytes)",
                trimmed,
                meta.len()
            ));
        }
        let bytes = std::fs::read(p).map_err(|e| {
            format!(
                "INSUFFICIENT_MULTIVIEW_EVIDENCE: failed to read '{}': {}",
                trimmed, e
            )
        })?;
        if !bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
            return Err(format!(
                "INSUFFICIENT_MULTIVIEW_EVIDENCE: '{}' is not a valid PNG render",
                trimmed
            ));
        }
        let canon = p
            .canonicalize()
            .unwrap_or_else(|_| p.to_path_buf())
            .to_string_lossy()
            .to_string();
        if !seen.insert(canon.clone()) {
            continue;
        }
        let fname_lc = p
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if fname_lc.contains("multiscale")
            || fname_lc.contains("turnaround")
            || fname_lc.contains("ortho")
            || fname_lc.contains("multiview")
            || fname_lc.contains("views")
        {
            has_multiview_sheet = true;
        }
        if thumbnails.len() < 2 {
            thumbnails.push(format!(
                "data:image/png;base64,{}",
                base64::engine::general_purpose::STANDARD.encode(&bytes)
            ));
        }
        valid_paths.push(canon);
    }

    if valid_paths.len() < 2 && !has_multiview_sheet {
        return Err(
            "INSUFFICIENT_MULTIVIEW_EVIDENCE: appealing an audit gate requires >= 2 distinct PNG camera renders (or >= 1 turnaround/multiscale/ortho contact sheet PNG) proving you visually verified multiple angles first.".into(),
        );
    }
    Ok((valid_paths, thumbnails))
}

/// Submit a false-positive audit appeal for explicit human multiview review.
/// Never auto-approves; creates a Studio Decision Tray entry (`audit_appeal:approve` vs `audit_appeal:reject`)
/// pinned to the exact current `world.revision`.
pub async fn run_request_audit_appeal(
    state: Arc<crate::server::AppState>,
    world_id: Option<&str>,
    args: &Value,
) -> Result<Value, String> {
    let wf = state.workflows.get_or_create(world_id, None);
    let rationale = args
        .get("rationale")
        .or_else(|| args.get("reason"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if rationale.chars().count() < 12 {
        return Err(
            "INVALID_APPEAL_RATIONALE: provide 'rationale' (>= 12 chars) explaining why multiview visual inspection confirms a false positive.".into(),
        );
    }
    let raw_views: Vec<String> = args
        .get("evidence_views")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|x| x.as_str().map(|s| s.to_string()))
                .collect()
        })
        .unwrap_or_default();
    let (evidence_views, thumbnails) = validate_multiview_evidence(&raw_views)?;

    let req_codes: Vec<String> = args
        .get("defect_codes")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|x| x.as_str().map(|s| s.trim().to_ascii_uppercase()))
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default();

    let wf_b = wf.clone();
    let (rev, blocking_codes, bounds) = tokio::task::spawn_blocking(move || {
        let w = wf_b.world.read();
        let rev = w.revision;
        let audit = crate::weak_mode::run_craft_audit(&w, &json!({}))?;
        let codes: Vec<String> = audit["blocking_defects"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|d| {
                        d.get("code")
                            .and_then(|v| v.as_str())
                            .map(|s| s.to_string())
                    })
                    .collect()
            })
            .unwrap_or_default();
        let bb = w.occupied_bounds();
        Ok::<_, String>((rev, codes, bb))
    })
    .await
    .map_err(|e| format!("Appeal audit worker failed: {}", e))??;

    if blocking_codes.is_empty() {
        return Ok(json!({
            "ok": true,
            "mode": "appeal_audit",
            "status": "not_needed",
            "world_id": wf.id,
            "world_revision": rev,
            "message": "No blocking defects present on current world revision."
        }));
    }

    let appealed_codes: Vec<String> = if req_codes.is_empty() {
        blocking_codes
    } else {
        req_codes
    };

    let thumb_a = thumbnails.first().cloned().unwrap_or_default();
    let thumb_b = thumbnails
        .get(1)
        .cloned()
        .unwrap_or_else(|| thumb_a.clone());
    let prompt = format!(
        "模型多视图自检认为以下阻断门禁为误杀（rev={}）：[{}]。申诉理由：{}。请人工核对多视图渲染后决定是否跳过当前版本检测。",
        rev,
        appealed_codes.join(", "),
        rationale
    );
    let options = vec![
        DecisionOption {
            index: 1,
            variant_id: "audit_appeal:approve".to_string(),
            label: format!("人工确认无误 · 跳过检测 (rev {})", rev),
            axis: "audit_appeal".to_string(),
            axis_value: "approve".to_string(),
            note: format!("仅对当前 rev={} 放行：[{}]", rev, appealed_codes.join(", ")),
            thumbnail: thumb_a,
            audit: None,
        },
        DecisionOption {
            index: 2,
            variant_id: "audit_appeal:reject".to_string(),
            label: "驳回申诉 · 维持阻断门禁".to_string(),
            axis: "audit_appeal".to_string(),
            axis_value: "reject".to_string(),
            note: "确认存在真实问题，要求模型继续修复".to_string(),
            thumbnail: thumb_b,
            audit: None,
        },
    ];

    let rec = state.workflows.decisions.create(CreateDecisionSpec {
        world_id: wf.id.clone(),
        group: "audit_appeal".to_string(),
        prompt,
        bounds,
        options,
        recommended_variant_id: None,
        allow_multi: false,
        task_id: args
            .get("task_id")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string()),
        agent_id: args
            .get("agent_id")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string()),
        model: args
            .get("model")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string()),
        round: None,
    })?;

    {
        let mut w = wf.world.write();
        w.pending_audit_appeal = Some(crate::world::PendingAuditAppeal {
            decision_id: rec.id.clone(),
            world_revision: rev,
            appealed_codes: appealed_codes.clone(),
            evidence_views: evidence_views.clone(),
            model_rationale: rationale.clone(),
            created_at: now_unix(),
            approval_token: None,
            approved_by_studio_actor: None,
            studio_reviewer_note: None,
            token_consumed: false,
        });
    }

    let ws_clients = wf
        .tx_ws
        .receiver_count()
        .max(state.workflows.tx_global.receiver_count());
    let ws_msg = json!({
        "type": "decision_created",
        "world_id": wf.id,
        "decision": rec,
    })
    .to_string();
    let _ = wf.tx_ws.send(crate::server::WsEvent::Text(ws_msg.clone()));
    let _ = state.workflows.tx_global.send(ws_msg);

    let compact = rec.compact_json(state.port);
    let studio_url = compact["studio_url"].as_str().unwrap_or("").to_string();
    let next_step = if ws_clients > 0 {
        format!(
            "Audit appeal pushed to {} live Studio viewport(s) at {}. Call `ouranix_inspect_region(mode=\"appeal_audit\", action=\"await\", decision_id=\"{}\", timeout_sec=120)` to receive the Studio-minted one-time `approval_token` once the human clicks Approve, then call `action=\"resolve\"` with that `approval_token`.",
            ws_clients, studio_url, rec.id
        )
    } else {
        format!(
            "No Studio client connected. Blocking audit appeals CANNOT be self-approved via `human_confirmed=true`. Ask the human reviewer to open Ouranix Studio at {}, inspect the multiview evidence images ({:?}) and blocking codes ({:?}), and click Approve to mint a one-time `approval_token` bound to (decision_id=\"{}\", world_revision={}); then redeem it via `action=\"resolve\"` with `approval_token`.",
            studio_url, evidence_views, appealed_codes, rec.id, rev
        )
    };

    Ok(json!({
        "ok": true,
        "mode": "appeal_audit",
        "action": "request",
        "status": "pending_studio_human_review",
        "decision_id": rec.id,
        "world_id": wf.id,
        "world_revision": rev,
        "appealed_codes": appealed_codes,
        "evidence_views": evidence_views,
        "studio_url": studio_url,
        "ws_clients": ws_clients,
        "requires_studio_approval_token": true,
        "next_step": next_step,
    }))
}

/// Redeem a Studio-issued one-time `approval_token` (bound to exact `decision_id` + `world.revision`)
/// to activate a revision-pinned `AuditWaiver`, or cleanly reject a pending audit appeal.
///
/// SECURITY: Requests containing only `human_confirmed=true` without a valid Studio-minted
/// `approval_token` are STRICTLY REJECTED for all blocking codes so agents can NEVER self-approve.
pub async fn run_resolve_audit_appeal(
    state: Arc<crate::server::AppState>,
    arg_world: Option<&str>,
    args: &Value,
    action_hint: &str,
) -> Result<Value, String> {
    let dec_id = args
        .get("decision_id")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or("appeal_audit(action='resolve') requires 'decision_id'")?
        .to_string();
    let decision_str = if action_hint == "approve" || action_hint == "reject" {
        action_hint
    } else {
        args.get("decision")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
    };
    let approve = match decision_str.to_ascii_lowercase().as_str() {
        "approve" | "approved" | "pass" | "waive" => true,
        "reject" | "rejected" | "deny" => false,
        _ => {
            return Err(
                "appeal_audit(action='resolve') requires decision='approve' or 'reject'".into(),
            );
        }
    };

    let wid_from_dec = state
        .workflows
        .decisions
        .get(&dec_id)
        .map(|d| d.world_id.clone());
    let target_wid = wid_from_dec.as_deref().or(arg_world);
    let wf = state.workflows.get_or_create(target_wid, None);

    if !approve {
        let dec_clone = dec_id.clone();
        let wf_b = wf.clone();
        let _ = tokio::task::spawn_blocking(move || {
            let mut w = wf_b.world.write();
            if w.pending_audit_appeal
                .as_ref()
                .is_some_and(|p| p.decision_id == dec_clone)
            {
                w.pending_audit_appeal = None;
            }
        })
        .await;
        let _ = run_cancel_decision(&state, &dec_id);
        return Ok(json!({
            "ok": true,
            "mode": "appeal_audit",
            "action": "appeal_rejected",
            "decision_id": dec_id,
            "world_id": wf.id,
        }));
    }

    let provided_token = args
        .get("approval_token")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            "APPROVAL_TOKEN_REQUIRED: blocking audit appeals cannot be self-approved by passing human_confirmed=true alone. A human reviewer must inspect the multiview renders and click Approve in Ouranix Studio to mint a one-time approval_token bound to (decision_id, world_revision), then pass that approval_token to resolve.".to_string()
        })?
        .to_string();

    let extra_note = args
        .get("reviewer_note")
        .or_else(|| args.get("reason"))
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let wf_b = wf.clone();
    let dec_clone = dec_id.clone();
    let waiver = tokio::task::spawn_blocking(move || {
        let mut w = wf_b.world.write();
        let cur_rev = w.revision;
        let Some(p) = w.pending_audit_appeal.as_mut() else {
            return Err(format!(
                "APPEAL_NOT_FOUND: no pending audit appeal '{}' on world '{}'.",
                dec_clone, wf_b.id
            ));
        };
        if p.decision_id != dec_clone {
            return Err(format!(
                "APPEAL_ID_MISMATCH: expected active decision_id '{}', got '{}'.",
                p.decision_id, dec_clone
            ));
        }
        if p.token_consumed {
            return Err(
                "APPROVAL_TOKEN_CONSUMED: this one-time approval_token has already been redeemed."
                    .into(),
            );
        }
        let Some(expected_tok) = p.approval_token.as_deref() else {
            return Err(
                "APPROVAL_TOKEN_NOT_ISSUED: human reviewer has not clicked Approve in Ouranix Studio for this appeal yet."
                    .into(),
            );
        };
        if !ct_eq_str(&provided_token, expected_tok) {
            return Err(
                "INVALID_APPROVAL_TOKEN: approval_token does not match the Studio-issued token for this decision_id."
                    .into(),
            );
        }
        if cur_rev != p.world_revision {
            return Err(format!(
                "REVISION_CONFLICT: world edited after approval_token was issued (token_rev={}, current_rev={}); re-render multiview evidence and submit a new appeal.",
                p.world_revision, cur_rev
            ));
        }

        // Redeem one-time token: invalidate token immediately so replay is impossible.
        p.token_consumed = true;
        p.approval_token = None;
        let reviewer_note = extra_note
            .or_else(|| p.studio_reviewer_note.clone())
            .unwrap_or_default();
        let actor = p
            .approved_by_studio_actor
            .clone()
            .unwrap_or_else(|| "human_studio".to_string());
        let waiver = crate::world::AuditWaiver {
            decision_id: p.decision_id.clone(),
            world_revision: cur_rev,
            waived_codes: p.appealed_codes.clone(),
            evidence_views: p.evidence_views.clone(),
            model_rationale: p.model_rationale.clone(),
            reviewer_note,
            approved_by: format!("{actor} (studio_token)"),
            approved_at: now_unix(),
        };
        w.audit_waiver = Some(waiver.clone());
        Ok::<crate::world::AuditWaiver, String>(waiver)
    })
    .await
    .map_err(|e| format!("Appeal resolve worker error: {e}"))??;

    let wf_audit = wf.clone();
    let audit_after = tokio::task::spawn_blocking(move || {
        let w = wf_audit.world.read();
        crate::weak_mode::run_craft_audit(&w, &json!({}))
            .unwrap_or_else(|e| json!({ "verdict": "UNKNOWN", "error": e }))
    })
    .await
    .unwrap_or_else(|e| json!({ "verdict": "UNKNOWN", "error": e.to_string() }));

    let ws_msg = json!({
        "type": "audit_waiver_activated",
        "world_id": wf.id,
        "decision_id": dec_id,
        "audit_waiver": waiver,
    })
    .to_string();
    let _ = wf.tx_ws.send(crate::server::WsEvent::Text(ws_msg.clone()));
    let _ = state.workflows.tx_global.send(ws_msg);

    Ok(json!({
        "ok": true,
        "mode": "appeal_audit",
        "action": "appeal_approved",
        "decision_id": dec_id,
        "world_id": wf.id,
        "world_revision": waiver.world_revision,
        "token_redeemed": true,
        "audit_waiver": waiver,
        "audit_after": audit_after,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_spec() -> CreateDecisionSpec {
        CreateDecisionSpec {
            world_id: "w1".into(),
            group: "roof-draft".into(),
            prompt: "屋顶轮廓选哪一种？".into(),
            bounds: Some([-10, 64, -10, 10, 82, 10]),
            options: vec![
                DecisionOption {
                    index: 1,
                    variant_id: "var-a".into(),
                    label: "方案 A · 凹曲坡顶".into(),
                    axis: "roof_profile".into(),
                    axis_value: "concave".into(),
                    note: "檐口舒展".into(),
                    thumbnail: "data:image/jpeg;base64,AAA".into(),
                    audit: None,
                },
                DecisionOption {
                    index: 2,
                    variant_id: "var-b".into(),
                    label: "方案 B · 直坡悬山".into(),
                    axis: "roof_profile".into(),
                    axis_value: "straight".into(),
                    note: "线条硬朗".into(),
                    thumbnail: "data:image/jpeg;base64,BBB".into(),
                    audit: None,
                },
            ],
            recommended_variant_id: Some("var-a".into()),
            allow_multi: false,
            task_id: Some("T01_canal_station".into()),
            agent_id: Some("agent_test".into()),
            model: Some("test-model-1".into()),
            round: Some(1),
        }
    }

    #[test]
    fn test_decision_first_wins_idempotency_and_telemetry() {
        let tmp = std::env::temp_dir().join(format!("ouranix_dec_test_{}", now_unix()));
        let reg = DecisionRegistry::new(tmp.clone());
        let dec = reg.create(sample_spec()).expect("create decision");
        assert_eq!(dec.status, "pending");
        assert_eq!(reg.list_pending(Some("w1")).len(), 1);

        // First answer succeeds (human overrides audit recommendation -> diverged_from_audit = true)
        let (wid, opt, claimed) = reg
            .claim_answer(
                &dec.id,
                Some(2),
                None,
                "human_studio",
                Some("更喜欢硬朗直坡".into()),
            )
            .expect("first answer");
        assert_eq!(wid, "w1");
        assert_eq!(opt.variant_id, "var-b");
        assert_eq!(claimed.diverged_from_audit, Some(true));
        let fin = reg
            .finalize_answer(&dec.id, json!({"verdict": "PASS"}))
            .expect("finalize");
        assert_eq!(fin.status, "answered");

        // Second answer from another endpoint MUST be rejected cleanly!
        let dup = reg.claim_answer(&dec.id, Some(1), None, "human_chat", None);
        assert!(matches!(dup, Err(DecisionError::AlreadyAnswered { .. })));

        // Compact receipt must omit raw base64 thumbnail
        let compact = fin.compact_json(7860);
        assert!(compact["options"][0].get("thumbnail").is_none());
        assert_eq!(compact["options"][0]["has_thumbnail"], json!(true));
        assert!(
            compact["studio_url"]
                .as_str()
                .unwrap()
                .contains(&format!("decision={}", dec.id))
        );

        let tel = std::fs::read_to_string(tmp.join("decision_choices.jsonl")).unwrap();
        assert!(tel.contains("\"diverged_from_audit\":true"));
        assert!(tel.contains("\"schema_version\":2"));
        assert!(tel.contains("\"task_id\":\"T01_canal_station\""));
        assert!(tel.contains("\"chosen_axis\":\"roof_profile\""));
        assert!(tel.contains("\"options\":["));
        assert!(
            !tel.contains("data:image/jpeg"),
            "Telemetry must never embed raw base64 thumbnails"
        );

        let (summary, entries) =
            reg.read_choice_telemetry(Some("T01_canal_station"), Some("agent_test"), 50);
        assert_eq!(summary["total_decisions"], json!(1));
        assert_eq!(summary["human_decisions"], json!(1));
        assert_eq!(summary["pairwise_pairs"], json!(1));
        assert_eq!(summary["diverged_count"], json!(1));
        assert_eq!(summary["divergence_rate"], json!(1.0));
        assert_eq!(summary["by_axis"]["roof_profile"]["diverged"], json!(1));
        assert_eq!(entries.len(), 1);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_decision_await_wakes_immediately_on_answer() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        rt.block_on(async {
            let tmp = std::env::temp_dir().join(format!("ouranix_dec_wait_{}", now_unix()));
            let reg = Arc::new(DecisionRegistry::new(tmp.clone()));
            let dec = reg.create(sample_spec()).expect("create");
            let dec_id = dec.id.clone();

            let reg_bg = reg.clone();
            let id_bg = dec_id.clone();
            tokio::spawn(async move {
                tokio::time::sleep(Duration::from_millis(60)).await;
                let _ = reg_bg.claim_answer(&id_bg, Some(1), None, "human_studio", None);
                let _ = reg_bg.finalize_answer(&id_bg, json!({"verdict": "PASS"}));
            });

            let t0 = std::time::Instant::now();
            let res = reg.await_decision(&dec_id, 5000).await.expect("record");
            assert_eq!(res.status, "answered");
            assert_eq!(res.chosen_variant_id.as_deref(), Some("var-a"));
            assert!(t0.elapsed() < Duration::from_secs(2));
            let _ = std::fs::remove_dir_all(&tmp);
        });
    }

    #[test]
    fn test_validate_multiview_evidence_enforces_real_pngs_and_multiangle_coverage() {
        let tmp = std::env::temp_dir().join(format!("ouranix_appeal_mv_{}", now_unix()));
        let _ = std::fs::create_dir_all(&tmp);
        let mut fake_png = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        fake_png.extend_from_slice(&vec![0u8; 256]);
        let p_front = tmp.join("front.png");
        let p_back = tmp.join("back.png");
        let p_sheet = tmp.join("turnaround_sheet.png");
        let p_bad = tmp.join("not_png.png");
        std::fs::write(&p_front, &fake_png).unwrap();
        std::fs::write(&p_back, &fake_png).unwrap();
        std::fs::write(&p_sheet, &fake_png).unwrap();
        std::fs::write(&p_bad, vec![0x00u8; 256]).unwrap();

        // 0 images or single non-sheet image must fail loud
        assert!(
            validate_multiview_evidence(&[])
                .unwrap_err()
                .contains("INSUFFICIENT_MULTIVIEW_EVIDENCE")
        );
        assert!(
            validate_multiview_evidence(&[p_front.to_string_lossy().to_string()])
                .unwrap_err()
                .contains("INSUFFICIENT_MULTIVIEW_EVIDENCE")
        );
        // Corrupt non-PNG file must fail loud
        assert!(
            validate_multiview_evidence(&[
                p_front.to_string_lossy().to_string(),
                p_bad.to_string_lossy().to_string()
            ])
            .unwrap_err()
            .contains("not a valid PNG")
        );
        // 2 distinct valid PNG views pass and produce 2 base64 thumbnails
        let (paths2, thumbs2) = validate_multiview_evidence(&[
            p_front.to_string_lossy().to_string(),
            p_back.to_string_lossy().to_string(),
        ])
        .expect("2 distinct views must pass");
        assert_eq!(paths2.len(), 2);
        assert_eq!(thumbs2.len(), 2);
        assert!(thumbs2[0].starts_with("data:image/png;base64,"));

        // Single turnaround/multiscale contact sheet passes
        let (paths_s, thumbs_s) =
            validate_multiview_evidence(&[p_sheet.to_string_lossy().to_string()])
                .expect("turnaround contact sheet must pass");
        assert_eq!(paths_s.len(), 1);
        assert_eq!(thumbs_s.len(), 1);

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
