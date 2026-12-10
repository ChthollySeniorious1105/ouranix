use crate::server::WsEvent;
use crate::world::World;
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::sync::broadcast;

pub fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Crash-safe atomic file writer: writes to `<path>.tmp`, flushes & `sync_all()`s,
/// optionally preserves and fsyncs the previous version as `<path>.bak`, and atomically renames
/// into place with short retry backoff for transient Windows Defender / indexer locks.
pub fn write_file_atomic(path: &Path, bytes: &[u8], keep_bak: bool) -> Result<(), String> {
    crate::lock_order::assert_no_world_lock_for_io("write_file_atomic");
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Create dir failed: {}", e))?;
    }
    let fname = path.file_name().and_then(|s| s.to_str()).unwrap_or("file");
    let tmp_path = path.with_file_name(format!("{}.tmp", fname));
    {
        let mut f = fs::File::create(&tmp_path)
            .map_err(|e| format!("Create temp file {} failed: {}", tmp_path.display(), e))?;
        f.write_all(bytes)
            .map_err(|e| format!("Write temp file {} failed: {}", tmp_path.display(), e))?;
        f.sync_all()
            .map_err(|e| format!("fsync temp file {} failed: {}", tmp_path.display(), e))?;
    }
    if keep_bak && path.is_file() {
        let bak_path = path.with_file_name(format!("{}.bak", fname));
        let bak_tmp = path.with_file_name(format!("{}.bak.tmp", fname));
        if fs::copy(path, &bak_tmp).is_ok() {
            if let Ok(bf) = fs::OpenOptions::new().write(true).open(&bak_tmp) {
                let _ = bf.sync_all();
            }
            for attempt in 0..3u32 {
                if fs::rename(&bak_tmp, &bak_path).is_ok() {
                    break;
                }
                if attempt + 1 < 3 {
                    std::thread::sleep(std::time::Duration::from_millis(10 * (attempt as u64 + 1)));
                }
            }
            let _ = fs::remove_file(&bak_tmp);
        }
    }
    // Note: std::fs::rename uses rename(2) on Unix and MoveFileExW(MOVEFILE_REPLACE_EXISTING) on Windows.
    // Never unlink `path` before rename succeeds: retrying rename directly avoids creating a data-loss window
    // on transient Windows Defender / indexer sharing locks.
    let mut last_err: Option<std::io::Error> = None;
    for attempt in 0..5u32 {
        match fs::rename(&tmp_path, path) {
            Ok(()) => return Ok(()),
            Err(e) => {
                last_err = Some(e);
                if attempt + 1 < 5 {
                    std::thread::sleep(std::time::Duration::from_millis(15 * (attempt as u64 + 1)));
                }
            }
        }
    }
    let _ = fs::remove_file(&tmp_path);
    Err(format!(
        "Atomic rename {} failed after retry: {}",
        path.display(),
        last_err
            .map(|e| e.to_string())
            .unwrap_or_else(|| "unknown".into())
    ))
}

pub fn sanitize_world_id(raw: &str) -> String {
    let clean: String = raw
        .trim()
        .to_lowercase()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let trimmed = clean.trim_matches('-').to_string();
    if trimmed.is_empty() {
        "default".to_string()
    } else {
        let mut id: String = trimmed.chars().take(48).collect();
        if crate::io_guard::is_windows_reserved_name(&id) {
            id = format!("_{}", id);
        }
        id
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedProjectMeta {
    pub id: String,
    pub title: String,
    pub min_y_limit: i32,
    pub max_y_limit: i32,
    pub spawn: [i32; 3],
    pub chunk_count: usize,
    pub non_air_blocks: usize,
    pub saved_at: u64,
}

/// Diagnostic record for a corrupted or unreadable file under `projects/` skipped safely at startup.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CorruptedWorldEntry {
    pub world_id: String,
    pub file: String,
    /// `"meta_json"` | `"world_ovz"` | `"session_state"`
    pub kind: String,
    pub error: String,
    pub has_backup: bool,
    pub recovery_hint: String,
}

mod manager;
mod ovz;
pub use manager::*;
pub use ovz::*;

#[derive(Debug, Clone, Serialize)]
pub struct WorkflowSummary {
    pub id: String,
    pub title: String,
    pub status: String, // "idle" | "building" | "saved"
    pub last_activity: String,
    pub chunk_count: usize,
    pub non_air_blocks: usize,
    pub loaded: bool,
    pub has_saved_file: bool,
    pub updated_at: u64,
    pub saved_at: Option<u64>,
    pub active: bool,
}

pub struct WorkflowEntry {
    pub id: String,
    pub title: RwLock<String>,
    pub world: Arc<crate::lock_order::WorldRwLock<World>>,
    pub tx_ws: broadcast::Sender<WsEvent>,
    pub status: RwLock<String>,
    pub last_activity: RwLock<String>,
    pub updated_at: RwLock<u64>,
    pub saved_at: RwLock<Option<u64>>,
    pub loaded: RwLock<bool>,
    pub cached_chunks: RwLock<usize>,
    pub cached_blocks: RwLock<usize>,
    pub last_saved_rev: RwLock<u64>,
    pub last_autosave_rev: RwLock<u64>,
    pub last_access_seq: RwLock<u64>,
    /// Recorded deterministic build steps for one-click `.recipe.json` export (`GET /api/recipe`).
    pub recipe_steps: RwLock<Vec<crate::recipe::RecipeStep>>,
    /// When true, suppresses Studio WS broadcasts during a `dry_run` preview rollback window.
    pub dry_run_active: std::sync::atomic::AtomicBool,
    /// Serializes `dry_run` rollback previews on this workflow so live edits never interleave.
    pub dry_run_lock: tokio::sync::Mutex<()>,
}

impl WorkflowEntry {
    pub fn new(
        id: String,
        title: String,
        assets_dir: &Path,
        mods: Option<&Arc<crate::lock_order::ModsRwLock<crate::mods::ModRegistry>>>,
        loaded: bool,
    ) -> Self {
        let allow_auto = mods.map(|m| m.read().allow_auto_mc_jar).unwrap_or(true);
        let mut w = World::new_with_auto_mc_jar(assets_dir, allow_auto);
        if let Some(m) = mods {
            let reg = m.read();
            w.palette.sync_from_mods(&reg);
        }
        w.name = title.clone();
        let init_rev = w.revision;
        let (tx_ws, _) = broadcast::channel(32768);
        Self {
            id,
            title: RwLock::new(title),
            world: Arc::new(crate::lock_order::WorldRwLock::new(w)),
            tx_ws,
            status: RwLock::new(if loaded { "idle" } else { "saved" }.to_string()),
            last_activity: RwLock::new(String::new()),
            updated_at: RwLock::new(now_unix()),
            saved_at: RwLock::new(None),
            loaded: RwLock::new(loaded),
            cached_chunks: RwLock::new(0),
            cached_blocks: RwLock::new(0),
            last_saved_rev: RwLock::new(init_rev),
            last_autosave_rev: RwLock::new(init_rev),
            last_access_seq: RwLock::new(1),
            recipe_steps: RwLock::new(Vec::new()),
            dry_run_active: std::sync::atomic::AtomicBool::new(false),
            dry_run_lock: tokio::sync::Mutex::new(()),
        }
    }

    pub fn record_recipe_step(&self, step: crate::recipe::RecipeStep) {
        let mut g = self.recipe_steps.write();
        if g.len() < crate::recipe::MAX_RECORDED_RECIPE_STEPS {
            g.push(step);
        }
    }

    pub fn clear_recipe_steps(&self) {
        self.recipe_steps.write().clear();
    }

    pub fn snapshot_recipe_steps(&self) -> Vec<crate::recipe::RecipeStep> {
        self.recipe_steps.read().clone()
    }

    pub fn summary(&self, projects_dir: &Path, active_id: &str) -> WorkflowSummary {
        let is_loaded = *self.loaded.read();
        let (chunks, blocks) = if is_loaded {
            let info = self.world.read().info();
            *self.cached_chunks.write() = info.chunk_count;
            *self.cached_blocks.write() = info.non_air_blocks;
            (info.chunk_count, info.non_air_blocks)
        } else {
            (*self.cached_chunks.read(), *self.cached_blocks.read())
        };
        let has_saved = projects_dir.join(format!("{}.ouranix", self.id)).is_file()
            || projects_dir.join(format!("{}.ouranos", self.id)).is_file();
        WorkflowSummary {
            id: self.id.clone(),
            title: self.title.read().clone(),
            status: self.status.read().clone(),
            last_activity: self.last_activity.read().clone(),
            chunk_count: chunks,
            non_air_blocks: blocks,
            loaded: is_loaded,
            has_saved_file: has_saved,
            updated_at: *self.updated_at.read(),
            saved_at: *self.saved_at.read(),
            active: self.id == active_id,
        }
    }
}

pub type LoadedWorkflow = (Arc<WorkflowEntry>, HashSet<(i32, i32)>);

/// Lightweight cross-session version snapshot metadata stored under `projects/.snapshots/<world_id>/index.json`.
/// Return tuple for workflow loads & crash-recovery restores.
pub type LoadedWorkflowResult = (Arc<WorkflowEntry>, HashSet<(i32, i32)>);
/// Return tuple for cross-session snapshot restores.
pub type RestoredSnapshotResult = (Arc<WorkflowEntry>, WorldSnapshotMeta, HashSet<(i32, i32)>);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorldSnapshotMeta {
    pub id: String,
    pub world_id: String,
    pub label: String,
    /// `"auto"` | `"manual"` | `"pre_restore"`
    pub kind: String,
    pub created_at: u64,
    pub non_air_blocks: usize,
    pub parts_count: usize,
    pub bytes: usize,
}

/// Crash-recovery candidate detected at startup when previous `.session_state.json` had `clean_shutdown == false`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CrashRecoveryInfo {
    pub world_id: String,
    pub title: String,
    pub updated_at: u64,
    pub non_air_blocks: usize,
    /// `"autosave"` | `"snapshot"`
    pub source: String,
    #[serde(default)]
    pub snapshot_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SessionMarker {
    clean_shutdown: bool,
    started_at: u64,
    updated_at: u64,
    pid: u32,
    #[serde(default)]
    last_world_id: Option<String>,
}

#[cfg(test)]
mod tests;
