use crate::server::WsEvent;
use crate::world::{SECTION_LEN, Section16, World};
use flate2::Compression;
use flate2::write::ZlibEncoder;
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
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

/// Explicit `.ouranix` format version constants (v1=`OUR2`, v2–v4=`OUR3`, v5=`OUR4` + Tagged TLV).
pub const OVZ_FORMAT_VERSION_V5: u16 = 5;
pub const OVZ_MAX_SUPPORTED_FORMAT_VERSION: u16 = OVZ_FORMAT_VERSION_V5;

/// Tagged TLV section identifiers for `OUR4` (`formatVersion = 5`) forward-compatible containers.
pub const OVZ_TLV_BLOCK_ENTITIES: u16 = 0x0001;
pub const OVZ_TLV_ANNOTATIONS: u16 = 0x0002;
pub const OVZ_TLV_DISPLAY_ENTITIES: u16 = 0x0003;
pub const OVZ_TLV_VERSION_META: u16 = 0x0004;
pub const OVZ_TLV_EMBEDDED_HEADS: u16 = 0x0005;
pub const OVZ_TLV_VANILLA_ENTITIES: u16 = 0x0006;
pub const OVZ_TLV_PARTS: u16 = 0x0007;
pub const OVZ_TLV_VARIANTS: u16 = 0x0008;
pub const OVZ_TLV_REFSPEC: u16 = 0x0009;

/// Inspect `.ouranix` binary header magic and return logical format family:
/// - `OUR2` -> `1`
/// - `OUR3` -> `3` (covers v2–v4 sequential JSON tails)
/// - `OUR4` -> explicit `u16` `formatVersion` stored at bytes `4..6` (`5`+)
pub fn inspect_ovz_format_version(data: &[u8]) -> Result<u16, String> {
    if data.len() < 8 {
        return Err(format!(
            "File too small ({} bytes; expected >= 8-byte OUR2/OUR3/OUR4 header)",
            data.len()
        ));
    }
    match &data[0..4] {
        b"OUR2" => Ok(1),
        b"OUR3" => Ok(3),
        b"OUR4" => {
            if data.len() < 12 {
                return Err(format!(
                    "Truncated OUR4 header ({} bytes; expected >= 12 bytes)",
                    data.len()
                ));
            }
            let fmt_ver = u16::from_le_bytes([data[4], data[5]]);
            if fmt_ver < OVZ_FORMAT_VERSION_V5 || fmt_ver > OVZ_MAX_SUPPORTED_FORMAT_VERSION {
                return Err(format!(
                    "Unsupported .ouranix OUR4 formatVersion {} (this build supports v5..=v{}; upgrade Ouranix to open newer snapshots)",
                    fmt_ver, OVZ_MAX_SUPPORTED_FORMAT_VERSION
                ));
            }
            Ok(fmt_ver)
        }
        magic => Err(format!(
            "Unsupported .ouranix snapshot magic {:?} (expected OUR2, OUR3, or OUR4)",
            String::from_utf8_lossy(magic)
        )),
    }
}

/// Fast non-destructive integrity check for an `.ouranix` / `.ouranos` binary payload (`OUR2` / `OUR3` / `OUR4` + zlib stream).
pub fn validate_ovz_bytes_integrity(data: &[u8]) -> Result<(), String> {
    let fmt_ver = inspect_ovz_format_version(data)?;
    let zlib_offset = if fmt_ver >= OVZ_FORMAT_VERSION_V5 {
        8usize
    } else {
        4usize
    };
    let raw = crate::io_guard::read_zlib_bounded(
        &data[zlib_offset..],
        crate::io_guard::MAX_DECOMPRESSED_WORLD_SNAP_BYTES,
        "ouranix_snapshot",
    )?;
    if raw.len() < 26 {
        return Err(format!(
            "Truncated decompressed snapshot payload ({} bytes)",
            raw.len()
        ));
    }
    let nlen = u16::from_le_bytes([raw[0], raw[1]]) as usize;
    if 2 + nlen + 24 > raw.len() {
        return Err("Truncated world header inside snapshot".to_string());
    }
    Ok(())
}

/// Non-destructive scan of `projects/` returning `(healthy_world_count, corrupted_entries)`.
/// Used by startup Safe Mode, `ouranix doctor`, and `ouranix diag`.
pub fn scan_corrupted_projects(projects_dir: &Path) -> (usize, Vec<CorruptedWorldEntry>) {
    let mut corrupted = Vec::new();
    let mut healthy_ids: HashSet<String> = HashSet::new();
    let Ok(rd) = fs::read_dir(projects_dir) else {
        return (0, corrupted);
    };
    let mut paths: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
    paths.sort();

    for p in &paths {
        if !p.is_file() {
            continue;
        }
        let fname = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
        if fname.ends_with(".tmp") || fname.ends_with(".bak") {
            continue;
        }
        if fname == ".session_state.json" {
            match fs::read_to_string(p)
                .map_err(|e| e.to_string())
                .and_then(|s| serde_json::from_str::<SessionMarker>(&s).map_err(|e| e.to_string()))
            {
                Ok(_) => {}
                Err(e) => corrupted.push(CorruptedWorldEntry {
                    world_id: ".session_state".to_string(),
                    file: fname.to_string(),
                    kind: "session_state".to_string(),
                    error: e,
                    has_backup: false,
                    recovery_hint:
                        "Ignored automatically; clean session marker is rewritten on startup."
                            .to_string(),
                }),
            }
            continue;
        }
        if fname.ends_with(".json") {
            let wid = fname
                .strip_suffix(".autosave.json")
                .or_else(|| fname.strip_suffix(".json"))
                .unwrap_or(fname)
                .to_string();
            match fs::read_to_string(p)
                .map_err(|e| e.to_string())
                .and_then(|s| {
                    serde_json::from_str::<SavedProjectMeta>(&s).map_err(|e| e.to_string())
                }) {
                Ok(meta) => {
                    healthy_ids.insert(meta.id);
                }
                Err(e) => {
                    let has_bak = projects_dir.join(format!("{}.bak", fname)).is_file()
                        || projects_dir.join(format!("{}.ouranix.bak", wid)).is_file();
                    corrupted.push(CorruptedWorldEntry {
                        world_id: wid.clone(),
                        file: fname.to_string(),
                        kind: "meta_json".to_string(),
                        error: e,
                        has_backup: has_bak,
                        recovery_hint: if has_bak {
                            format!(
                                "Skipped corrupted metadata; restore from '{}.bak' or start with `ouranix serve --safe-mode`.",
                                fname
                            )
                        } else {
                            format!(
                                "Skipped corrupted metadata '{}'; move it aside or start with `ouranix serve --safe-mode`.",
                                fname
                            )
                        },
                    });
                }
            }
            continue;
        }
        if fname.ends_with(".ouranix") || fname.ends_with(".ouranos") {
            let wid = fname
                .strip_suffix(".autosave.ouranix")
                .or_else(|| fname.strip_suffix(".autosave.ouranos"))
                .or_else(|| fname.strip_suffix(".ouranix"))
                .or_else(|| fname.strip_suffix(".ouranos"))
                .unwrap_or(fname)
                .to_string();
            match fs::read(p)
                .map_err(|e| e.to_string())
                .and_then(|b| validate_ovz_bytes_integrity(&b))
            {
                Ok(()) => {
                    healthy_ids.insert(wid);
                }
                Err(e) => {
                    let bak_p = projects_dir.join(format!("{}.bak", fname));
                    let bak_ok = bak_p.is_file()
                        && fs::read(&bak_p)
                            .ok()
                            .is_some_and(|b| validate_ovz_bytes_integrity(&b).is_ok());
                    corrupted.push(CorruptedWorldEntry {
                        world_id: wid.clone(),
                        file: fname.to_string(),
                        kind: "world_ovz".to_string(),
                        error: e,
                        has_backup: bak_ok,
                        recovery_hint: if bak_ok {
                            format!(
                                "Primary '{}' is corrupted, but valid backup '{}.bak' is available and will be used automatically on load.",
                                fname, fname
                            )
                        } else {
                            format!(
                                "Corrupted snapshot '{}' skipped safely so other worlds stay accessible; inspect backups under projects/.snapshots/{}/.",
                                fname, wid
                            )
                        },
                    });
                }
            }
        }
    }
    (healthy_ids.len(), corrupted)
}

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

const MAX_SNAPSHOTS_PER_WORLD: usize = 24;
static SNAPSHOT_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

pub struct WorkflowManager {
    pub entries: RwLock<BTreeMap<String, Arc<WorkflowEntry>>>,
    pub active_id: RwLock<String>,
    pub tx_global: broadcast::Sender<String>,
    pub assets_dir: PathBuf,
    pub projects_dir: PathBuf,
    pub mods: Arc<crate::lock_order::ModsRwLock<crate::mods::ModRegistry>>,
    /// Maximum number of worlds kept resident in RAM (0 = unlimited). Excess idle worlds auto-offload to disk via LRU.
    pub max_resident_worlds: RwLock<usize>,
    /// Per-world Undo history depth limit applied to all resident/newly-created worlds.
    pub max_undo_depth: RwLock<usize>,
    access_clock: std::sync::atomic::AtomicU64,
    /// Pending ungraceful-exit recovery banner candidate detected at startup.
    pub pending_recovery: RwLock<Option<CrashRecoveryInfo>>,
    /// True when booted with `--safe-mode` (isolates corrupted files, skips crash auto-recovery/last-world restore).
    pub safe_mode: bool,
    /// Corrupted world metadata/snapshot files detected and skipped safely so the server never fails to boot.
    pub corrupted_worlds: RwLock<Vec<CorruptedWorldEntry>>,
    /// Dual-end interactive design-choice decision registry (Studio UI <-> Agent MCP/Pure-TCP).
    pub decisions: Arc<crate::decisions::DecisionRegistry>,
}

impl WorkflowManager {
    pub fn init(
        assets_dir: PathBuf,
        projects_dir: PathBuf,
        mods: Arc<crate::lock_order::ModsRwLock<crate::mods::ModRegistry>>,
    ) -> Self {
        Self::init_with_safe_mode(assets_dir, projects_dir, mods, false)
    }

    pub fn init_with_safe_mode(
        assets_dir: PathBuf,
        projects_dir: PathBuf,
        mods: Arc<crate::lock_order::ModsRwLock<crate::mods::ModRegistry>>,
        safe_mode: bool,
    ) -> Self {
        let _ = fs::create_dir_all(&projects_dir);
        let (tx_global, _) = broadcast::channel(1024);
        let mut map: BTreeMap<String, Arc<WorkflowEntry>> = BTreeMap::new();

        // Always perform a non-destructive corruption scan so a single broken file never blocks boot!
        let (_healthy_cnt, corrupted_list) = scan_corrupted_projects(&projects_dir);
        let unrecoverable_ids: HashSet<String> = corrupted_list
            .iter()
            .filter(|c| c.kind == "world_ovz" && !c.has_backup)
            .map(|c| c.world_id.clone())
            .collect();
        if !corrupted_list.is_empty() {
            eprintln!(
                "[Ouranix{}] Detected {} corrupted file(s) under {} (skipped safely so healthy worlds stay usable):",
                if safe_mode { " SAFE-MODE" } else { "" },
                corrupted_list.len(),
                projects_dir.display()
            );
            for c in &corrupted_list {
                eprintln!(
                    "  - [{}] {} ({}): {} -> {}",
                    c.kind, c.file, c.world_id, c.error, c.recovery_hint
                );
            }
        }

        // Scan existing saved projects in projects/*.json (and crash-recovery *.autosave.json) so builds persist across restarts!
        if let Ok(rd) = fs::read_dir(&projects_dir) {
            let mut entries_fs: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
            // Sort so primary *.json runs before *.autosave.json
            entries_fs.sort();
            for p in entries_fs {
                if p.extension().and_then(|s| s.to_str()) != Some("json") {
                    continue;
                }
                let fname = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
                if fname == ".session_state.json" {
                    continue;
                }
                let is_autosave = fname.ends_with(".autosave.json");
                if let Ok(txt) = fs::read_to_string(&p)
                    && let Ok(meta) = serde_json::from_str::<SavedProjectMeta>(&txt)
                {
                    // Skip worlds whose ONLY binary snapshot is unrecoverably corrupted (preserve disk file untouched).
                    if unrecoverable_ids.contains(&meta.id) {
                        let alt_ok = [
                            format!("{}.ouranix", meta.id),
                            format!("{}.autosave.ouranix", meta.id),
                            format!("{}.ouranix.bak", meta.id),
                            format!("{}.ouranos", meta.id),
                        ]
                        .into_iter()
                        .any(|cand| {
                            let cp = projects_dir.join(cand);
                            cp.is_file()
                                && fs::read(&cp)
                                    .ok()
                                    .is_some_and(|b| validate_ovz_bytes_integrity(&b).is_ok())
                        });
                        if !alt_ok {
                            continue;
                        }
                    }
                    if let Some(existing) = map.get(&meta.id) {
                        // If an autosave is strictly newer than the primary saved meta, surface its fresher stats!
                        let prev_ts = existing.saved_at.read().unwrap_or(0);
                        if is_autosave && meta.saved_at > prev_ts {
                            *existing.updated_at.write() = meta.saved_at;
                            *existing.cached_chunks.write() = meta.chunk_count;
                            *existing.cached_blocks.write() = meta.non_air_blocks;
                            *existing.last_activity.write() =
                                "发现自动恢复快照（点击加载继续编辑）".to_string();
                        }
                        continue;
                    }
                    let wf = Arc::new(WorkflowEntry::new(
                        meta.id.clone(),
                        meta.title.clone(),
                        &assets_dir,
                        Some(&mods),
                        false,
                    ));
                    *wf.saved_at.write() = Some(meta.saved_at);
                    *wf.updated_at.write() = meta.saved_at;
                    *wf.cached_chunks.write() = meta.chunk_count;
                    *wf.cached_blocks.write() = meta.non_air_blocks;
                    *wf.last_activity.write() = if is_autosave {
                        "自动备份恢复快照（点击加载继续编辑）".to_string()
                    } else {
                        "已保存存档（点击加载继续编辑）".to_string()
                    };
                    map.insert(meta.id, wf);
                }
            }
        }

        // In `--safe-mode` (or when all saved worlds were skipped / none exist), ensure a clean fresh `default` workspace is active!
        if map.is_empty() || (safe_mode && !map.contains_key("default")) {
            let def = Arc::new(WorkflowEntry::new(
                "default".to_string(),
                if safe_mode {
                    "Ouranix_SafeMode".to_string()
                } else {
                    "Ouranix_Realm".to_string()
                },
                &assets_dir,
                Some(&mods),
                true,
            ));
            if safe_mode {
                *def.last_activity.write() =
                    "Safe Mode 已启动（已隔离损坏文件，未自动加载旧世界）".to_string();
            }
            map.insert("default".to_string(), def);
        }

        let first_id = if safe_mode {
            "default".to_string()
        } else {
            map.keys()
                .next()
                .cloned()
                .unwrap_or_else(|| "default".to_string())
        };

        // Detect ungraceful prior shutdown via `.session_state.json` (suppressed in `--safe-mode` so broken autosaves never re-trigger).
        let session_path = projects_dir.join(".session_state.json");
        let mut detected_recovery: Option<CrashRecoveryInfo> = None;
        if !safe_mode
            && let Ok(raw) = fs::read_to_string(&session_path)
            && let Ok(prev) = serde_json::from_str::<SessionMarker>(&raw)
            && !prev.clean_shutdown
        {
            // Prefer freshest `.autosave.json` with blocks, or latest snapshot from `prev.last_world_id`
            let mut best_auto: Option<SavedProjectMeta> = None;
            if let Ok(rd) = fs::read_dir(&projects_dir) {
                for p in rd.flatten().map(|e| e.path()) {
                    let fname = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
                    if fname.ends_with(".autosave.json")
                        && let Ok(txt) = fs::read_to_string(&p)
                        && let Ok(meta) = serde_json::from_str::<SavedProjectMeta>(&txt)
                        && meta.non_air_blocks > 0
                        && !unrecoverable_ids.contains(&meta.id)
                        && best_auto
                            .as_ref()
                            .is_none_or(|cur| meta.saved_at > cur.saved_at)
                    {
                        best_auto = Some(meta);
                    }
                }
            }
            if let Some(meta) = best_auto {
                detected_recovery = Some(CrashRecoveryInfo {
                    world_id: meta.id,
                    title: meta.title,
                    updated_at: meta.saved_at,
                    non_air_blocks: meta.non_air_blocks,
                    source: "autosave".to_string(),
                    snapshot_id: None,
                });
            } else if let Some(ref prev_wid) = prev.last_world_id {
                let clean = sanitize_world_id(prev_wid);
                let snaps = Self::read_snapshot_index_for(&projects_dir, &clean);
                if let Some(latest) = snaps.first()
                    && latest.non_air_blocks > 0
                {
                    let title = map
                        .get(&clean)
                        .map(|e| e.title.read().clone())
                        .unwrap_or_else(|| clean.clone());
                    detected_recovery = Some(CrashRecoveryInfo {
                        world_id: clean,
                        title,
                        updated_at: latest.created_at,
                        non_air_blocks: latest.non_air_blocks,
                        source: "snapshot".to_string(),
                        snapshot_id: Some(latest.id.clone()),
                    });
                }
            }
        }
        let now = now_unix();
        let marker = SessionMarker {
            clean_shutdown: false,
            started_at: now,
            updated_at: now,
            pid: std::process::id(),
            last_world_id: Some(first_id.clone()),
        };
        if let Ok(js) = serde_json::to_string_pretty(&marker) {
            let _ = write_file_atomic(&session_path, js.as_bytes(), false);
        }

        let decisions_dir = projects_dir
            .parent()
            .unwrap_or(projects_dir.as_path())
            .to_path_buf();
        Self {
            entries: RwLock::new(map),
            active_id: RwLock::new(first_id),
            tx_global,
            assets_dir,
            projects_dir,
            mods,
            max_resident_worlds: RwLock::new(8),
            max_undo_depth: RwLock::new(32),
            access_clock: std::sync::atomic::AtomicU64::new(2),
            pending_recovery: RwLock::new(detected_recovery),
            safe_mode,
            corrupted_worlds: RwLock::new(corrupted_list),
            decisions: Arc::new(crate::decisions::DecisionRegistry::new(decisions_dir)),
        }
    }

    pub fn corrupted_worlds(&self) -> Vec<CorruptedWorldEntry> {
        self.corrupted_worlds.read().clone()
    }

    pub fn is_safe_mode(&self) -> bool {
        self.safe_mode
    }

    /// Configure LRU resident-world cap (`0` = unlimited) and per-world Undo stack depth cap (`1..=256`).
    pub fn set_memory_limits(&self, max_resident_worlds: usize, max_undo_depth: usize) {
        let depth = max_undo_depth.clamp(1, 256);
        *self.max_resident_worlds.write() = max_resident_worlds;
        *self.max_undo_depth.write() = depth;
        let entries: Vec<Arc<WorkflowEntry>> = self.entries.read().values().cloned().collect();
        for wf in entries {
            wf.world.write().set_max_undo_depth(depth);
        }
        let _ = self.evict_lru_idle_worlds(None);
    }

    #[inline]
    pub fn touch_access(&self, wf: &WorkflowEntry) {
        let seq = self
            .access_clock
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        *wf.last_access_seq.write() = seq;
    }

    /// Count how many workflows currently hold chunks resident in RAM.
    pub fn resident_world_count(&self) -> usize {
        let entries: Vec<Arc<WorkflowEntry>> = self.entries.read().values().cloned().collect();
        entries.iter().filter(|e| *e.loaded.read()).count()
    }

    /// LRU idle-world eviction: when resident world count exceeds `max_resident_worlds`,
    /// atomically snapshots the least-recently-used idle non-active worlds to disk (`<id>.autosave.ouranix`)
    /// and frees their in-memory chunks/undo buffers while keeping metadata intact for transparent lazy reload.
    pub fn evict_lru_idle_worlds(&self, protect_id: Option<&str>) -> usize {
        let cap = *self.max_resident_worlds.read();
        if cap == 0 {
            return 0;
        }
        let active = self.active_id.read().clone();
        let entries: Vec<Arc<WorkflowEntry>> = self.entries.read().values().cloned().collect();
        let mut loaded_count = 0usize;
        let mut candidates: Vec<(u64, Arc<WorkflowEntry>)> = Vec::new();
        for wf in entries {
            if !*wf.loaded.read() {
                continue;
            }
            loaded_count += 1;
            if wf.id == active || protect_id == Some(wf.id.as_str()) {
                continue;
            }
            let seq = *wf.last_access_seq.read();
            candidates.push((seq, wf));
        }
        if loaded_count <= cap {
            return 0;
        }
        candidates.sort_by_key(|(seq, _)| *seq);
        let to_evict = loaded_count - cap;
        let mut evicted = 0usize;

        for (_, wf) in candidates.into_iter().take(to_evict) {
            // Respect strict lock order (`mods.read` -> `world.read`), never hold locks across disk I/O!
            let snap_opt = {
                let reg = self.mods.read();
                let w = wf.world.read();
                if w.has_active_tx() {
                    None
                } else {
                    let info = w.info();
                    let title = wf.title.read().clone();
                    let ts = now_unix();
                    encode_world_ovz_with_mods(&w, Some(&reg))
                        .ok()
                        .map(|bytes| {
                            let meta = SavedProjectMeta {
                                id: wf.id.clone(),
                                title,
                                min_y_limit: info.min_y_limit,
                                max_y_limit: info.max_y_limit,
                                spawn: info.spawn,
                                chunk_count: info.chunk_count,
                                non_air_blocks: info.non_air_blocks,
                                saved_at: ts,
                            };
                            (
                                bytes,
                                meta,
                                w.revision,
                                info.chunk_count,
                                info.non_air_blocks,
                            )
                        })
                }
            };
            let Some((bytes, meta, rev, chunk_count, non_air_blocks)) = snap_opt else {
                continue;
            };
            let bin_path = self
                .projects_dir
                .join(format!("{}.autosave.ouranix", wf.id));
            let meta_path = self.projects_dir.join(format!("{}.autosave.json", wf.id));
            let meta_str = serde_json::to_string_pretty(&meta).unwrap_or_default();
            if write_file_atomic(&bin_path, &bytes, false).is_ok()
                && write_file_atomic(&meta_path, meta_str.as_bytes(), false).is_ok()
            {
                let mut w = wf.world.write();
                // Double-check no concurrent write raced while we wrote the snapshot to disk
                if w.revision == rev && !w.has_active_tx() {
                    w.release_chunks_for_eviction();
                    drop(w);
                    *wf.cached_chunks.write() = chunk_count;
                    *wf.cached_blocks.write() = non_air_blocks;
                    *wf.last_autosave_rev.write() = rev;
                    *wf.loaded.write() = false;
                    *wf.status.write() = "saved".to_string();
                    *wf.last_activity.write() =
                        "空闲世界已 LRU 落盘释放内存（下次访问自动恢复）".to_string();
                    evicted += 1;
                }
            }
        }
        if evicted > 0 {
            self.notify_list_changed();
        }
        evicted
    }

    /// Execute global or scoped (`bbox` / `label`) undo on a workflow, returning `(matched_label, reverted_voxels, dirty_chunks)`.
    pub fn undo_workflow_scoped(
        &self,
        wf: &Arc<WorkflowEntry>,
        bbox: Option<[i32; 6]>,
        label: Option<&str>,
        steps: usize,
    ) -> Option<crate::world::ScopedUndoResult> {
        self.ensure_loaded(wf);
        let mut w = wf.world.write();
        if let Some(b) = bbox {
            w.undo_in_bbox(b, label, steps)
        } else if let Some(lbl) = label.map(|s| s.trim()).filter(|s| !s.is_empty()) {
            w.undo_by_label(lbl)
        } else {
            let mut dirty_all = HashSet::new();
            let mut labels = Vec::new();
            let mut total_reverted_voxels = 0usize;
            for _ in 0..steps.clamp(1, 16) {
                if let Some((l, rev_vox, d)) = w.undo_with_count() {
                    labels.push(l);
                    total_reverted_voxels += rev_vox;
                    dirty_all.extend(d);
                } else {
                    break;
                }
            }
            if labels.is_empty() {
                None
            } else {
                Some((labels.join(","), total_reverted_voxels, dirty_all))
            }
        }
    }

    /// Recover from any caught handler panic by rolling back dangling uncommitted world transactions
    /// so partial mutations never leak into the world or desync the undo/redo stack.
    pub fn rollback_dangling_transactions(&self) -> usize {
        let entries: Vec<Arc<WorkflowEntry>> = self.entries.read().values().cloned().collect();
        let mut rolled_back = 0usize;
        for wf in entries {
            let mut w = wf.world.write();
            if w.has_active_tx() {
                let dirty = w.rollback_active_tx();
                rolled_back += 1;
                if !dirty.is_empty() {
                    let mut chunk_list: Vec<(i32, i32)> = dirty.into_iter().collect();
                    chunk_list.sort_by_key(|&(cx, cz)| {
                        (cx as i64) * (cx as i64) + (cz as i64) * (cz as i64)
                    });
                    let info = w.info();
                    let info_json = serde_json::json!({
                        "type": "world_info",
                        "world_id": wf.id,
                        "info": info,
                        "activity": "事务回滚恢复",
                    })
                    .to_string();
                    let _ = wf.tx_ws.send(WsEvent::DirtyChunks {
                        chunks: chunk_list,
                        info_json,
                    });
                }
            }
        }
        rolled_back
    }

    /// Sync all loaded workflows with the latest ModRegistry composite atlas and notify connected viewports!
    pub fn sync_all_worlds_with_mods(&self) -> (u32, u64) {
        let reg = self.mods.read();
        let grid_cols = reg.grid_cols;
        let version = reg.atlas_version;
        let mod_count = reg.mods.len();
        let mod_blocks = reg.blocks.len();
        let custom_head_count = reg.custom_heads.len();
        type RemeshJob = (Arc<WorkflowEntry>, Vec<(i32, i32)>, String);
        let entries: Vec<Arc<WorkflowEntry>> = self.entries.read().values().cloned().collect();
        let mut remesh_jobs: Vec<RemeshJob> = Vec::new();
        for wf in entries {
            let mut w = wf.world.write();
            let refreshed = w.palette.sync_from_mods(&reg);
            if refreshed {
                w.revision = w.revision.wrapping_add(1);
                let chunks: Vec<(i32, i32)> = w.chunks.keys().copied().collect();
                if !chunks.is_empty() {
                    let info = w.info();
                    let info_json = serde_json::json!({
                        "type": "world_info",
                        "world_id": wf.id,
                        "info": info,
                        "mods": {
                            "atlas_version": version,
                            "atlas_grid_cols": grid_cols,
                            "mod_count": mod_count,
                            "mod_blocks": mod_blocks,
                            "custom_head_count": custom_head_count,
                        }
                    })
                    .to_string();
                    remesh_jobs.push((wf.clone(), chunks, info_json));
                }
            }
        }
        drop(reg);
        if let Ok(msg) = serde_json::to_string(&serde_json::json!({
            "type": "atlas_updated",
            "version": version,
            "grid_cols": grid_cols,
            "mod_count": mod_count,
            "mod_blocks": mod_blocks,
            "custom_head_count": custom_head_count,
        })) {
            let _ = self.tx_global.send(msg);
        }
        for (wf, chunks, info_json) in remesh_jobs {
            let _ = wf.tx_ws.send(WsEvent::DirtyChunks { chunks, info_json });
        }
        (grid_cols, version)
    }

    pub fn broadcast_text_all(&self, msg: &str) {
        let _ = self.tx_global.send(msg.to_string());
    }

    pub fn notify_list_changed(&self) {
        let list = self.list_summaries();
        if let Ok(s) = serde_json::to_string(&serde_json::json!({
            "type": "workflows_updated",
            "workflows": list,
            "active_id": *self.active_id.read(),
        })) {
            let _ = self.tx_global.send(s);
        }
    }

    pub fn list_summaries(&self) -> Vec<WorkflowSummary> {
        let active = self.active_id.read().clone();
        let entries = self.entries.read();
        let mut out: Vec<WorkflowSummary> = entries
            .values()
            .map(|e| e.summary(&self.projects_dir, &active))
            .collect();
        out.sort_by(|a, b| {
            b.updated_at
                .cmp(&a.updated_at)
                .then_with(|| a.id.cmp(&b.id))
        });
        out
    }

    /// Resolve existing workflow or create a fresh parallel workflow on the fly!
    pub fn get_or_create(
        &self,
        world_id_opt: Option<&str>,
        title_hint: Option<&str>,
    ) -> Arc<WorkflowEntry> {
        let target_id = match world_id_opt {
            Some(raw) if !raw.trim().is_empty() => sanitize_world_id(raw),
            _ => self.active_id.read().clone(),
        };

        let existing = { self.entries.read().get(&target_id).cloned() };
        if let Some(wf) = existing {
            self.ensure_loaded(&wf);
            self.touch_access(&wf);
            return wf;
        }

        let title = title_hint
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&target_id)
            .to_string();
        let wf = Arc::new(WorkflowEntry::new(
            target_id.clone(),
            title,
            &self.assets_dir,
            Some(&self.mods),
            true,
        ));
        let undo_cap = *self.max_undo_depth.read();
        wf.world.write().set_max_undo_depth(undo_cap);
        self.touch_access(&wf);
        self.entries.write().insert(target_id.clone(), wf.clone());
        let _ = self.evict_lru_idle_worlds(Some(&target_id));
        self.notify_list_changed();
        wf
    }

    fn read_best_snapshot_bytes(
        &self,
        id: &str,
        prefer_autosave: bool,
    ) -> Result<Vec<Vec<u8>>, String> {
        let primary = self.projects_dir.join(format!("{}.ouranix", id));
        let bak = self.projects_dir.join(format!("{}.ouranix.bak", id));
        let autosave = self.projects_dir.join(format!("{}.autosave.ouranix", id));

        let mtime = |p: &Path| -> u64 {
            fs::metadata(p)
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0)
        };

        let mut candidates: Vec<PathBuf> = Vec::new();
        if prefer_autosave
            && autosave.is_file()
            && (!primary.is_file() || mtime(&autosave) >= mtime(&primary))
        {
            candidates.push(autosave.clone());
        }
        if primary.is_file() {
            candidates.push(primary);
        }
        if !prefer_autosave && autosave.is_file() {
            candidates.push(autosave);
        }
        if bak.is_file() {
            candidates.push(bak);
        }
        // Backward-compatibility: silently load legacy `.ouranos` snapshots created before the Ouranix rename!
        for legacy_suffix in [".ouranos", ".autosave.ouranos", ".ouranos.bak"] {
            let lp = self.projects_dir.join(format!("{}{}", id, legacy_suffix));
            if lp.is_file() {
                candidates.push(lp);
            }
        }
        let mut blobs = Vec::new();
        for p in candidates {
            if let Ok(b) = fs::read(&p) {
                blobs.push(b);
            }
        }
        if blobs.is_empty() {
            Err(format!("No saved snapshot found for '{}'", id))
        } else {
            Ok(blobs)
        }
    }

    /// Restore any embedded or disk/Mojang-backed custom player heads referenced by `wf` into `self.mods`,
    /// then synchronize `wf.world.palette` with the live composite atlas (deadlock-free lock ordering!).
    fn rehydrate_and_sync_world_heads(&self, wf: &Arc<WorkflowEntry>) {
        // 1. Collect embedded heads + skull profiles while holding only `wf.world.read()`
        let (embedded, skulls) = {
            let w = wf.world.read();
            let emb: Vec<crate::custom_heads::CustomHeadDef> =
                w.embedded_custom_heads.values().cloned().collect();
            let sk: Vec<(crate::custom_heads::SkullProfileData, Option<String>)> = w
                .block_entities
                .values()
                .filter_map(|be| be.skull.clone().map(|s| (s, be.custom_name.clone())))
                .collect();
            (emb, sk)
        };

        // 2. Determine which heads are missing from `ModRegistry` and rehydrate them without holding `world` lock
        let (missing_ids_present, lib_dir, existing_ids): (bool, PathBuf, HashSet<String>) = {
            let reg = self.mods.read();
            let ex: HashSet<String> = reg.custom_heads.keys().cloned().collect();
            let need_emb = embedded.iter().any(|d| !ex.contains(&d.id));
            let need_sk = skulls.iter().any(|(s, _)| {
                !s.head_id.is_empty()
                    && !ex.contains(&crate::custom_heads::sanitize_head_id(&s.head_id))
            });
            (need_emb || need_sk, reg.library_dir.clone(), ex)
        };

        let mut atlas_changed = false;
        if missing_ids_present {
            let mut to_load: Vec<crate::custom_heads::CustomHeadDef> = Vec::new();
            let mut seen: HashSet<String> = existing_ids;
            for def in embedded {
                if !def.id.is_empty() && seen.insert(def.id.clone()) {
                    to_load.push(def);
                }
            }
            for (sk, cname) in skulls {
                let hid = if !sk.head_id.trim().is_empty() {
                    crate::custom_heads::sanitize_head_id(&sk.head_id)
                } else {
                    continue;
                };
                if seen.contains(&hid) {
                    continue;
                }
                if let Some(def) = crate::custom_heads::try_rehydrate_head_from_skull(
                    &sk,
                    cname.as_deref(),
                    &lib_dir,
                ) {
                    seen.insert(def.id.clone());
                    to_load.push(def);
                }
            }
            if !to_load.is_empty() {
                let mut reg = self.mods.write();
                atlas_changed = reg.ensure_custom_heads_loaded(to_load, false);
            }
        }

        // 3. ALWAYS sync this world's palette against `ModRegistry` (takes `mods.read()` BEFORE `world.write()`)
        let broadcast_msg = {
            let reg = self.mods.read();
            let mut w = wf.world.write();
            w.palette.sync_from_mods(&reg);
            if atlas_changed {
                serde_json::to_string(&serde_json::json!({
                    "type": "atlas_updated",
                    "version": reg.atlas_version,
                    "grid_cols": reg.grid_cols,
                    "mod_count": reg.mods.len(),
                    "mod_blocks": reg.blocks.len(),
                    "custom_head_count": reg.custom_heads.len(),
                }))
                .ok()
            } else {
                None
            }
        };
        if let Some(msg) = broadcast_msg {
            let _ = self.tx_global.send(msg);
        }
    }

    pub fn ensure_loaded(&self, wf: &Arc<WorkflowEntry>) {
        if *wf.loaded.read() {
            self.touch_access(wf);
            return;
        }
        let undo_cap = *self.max_undo_depth.read();
        let mut decoded_ok = false;
        let mut had_blobs = false;
        let mut last_decode_err: Option<String> = None;
        if let Ok(blobs) = self.read_best_snapshot_bytes(&wf.id, true) {
            had_blobs = !blobs.is_empty();
            let mut w = wf.world.write();
            w.set_max_undo_depth(undo_cap);
            for bytes in blobs {
                match decode_world_ovz(&mut w, &bytes) {
                    Ok(_) => {
                        let rev = w.revision;
                        *wf.last_saved_rev.write() = rev;
                        *wf.last_autosave_rev.write() = rev;
                        decoded_ok = true;
                        break;
                    }
                    Err(e) => {
                        last_decode_err = Some(e);
                    }
                }
            }
        }
        if decoded_ok {
            self.rehydrate_and_sync_world_heads(wf);
        } else if had_blobs && let Some(err) = last_decode_err {
            eprintln!(
                "[Ouranix SAFE-LOAD] Skipped corrupted snapshot for world '{}': {}",
                wf.id, err
            );
            *wf.last_activity.write() =
                format!("存档解码失败已安全跳过（保留空白工作区）: {}", err);
            let mut cw = self.corrupted_worlds.write();
            if !cw
                .iter()
                .any(|c| c.world_id == wf.id && c.kind == "world_ovz")
            {
                cw.push(CorruptedWorldEntry {
                    world_id: wf.id.clone(),
                    file: format!("{}.ouranix", wf.id),
                    kind: "world_ovz".to_string(),
                    error: err,
                    has_backup: false,
                    recovery_hint: format!(
                        "Snapshot decode failed; inspect projects/.snapshots/{}/ or run `ouranix doctor`.",
                        wf.id
                    ),
                });
            }
        }
        // Rehydrate persisted `projects/<world_id>/refspec.json` across sessions if not already embedded
        {
            let mut w = wf.world.write();
            if w.refspec.is_none()
                && let Some(disk_spec) =
                    crate::refspec::load_refspec_from_project(&self.projects_dir, &wf.id)
            {
                w.refspec = Some(disk_spec);
            }
        }
        *wf.loaded.write() = true;
        self.touch_access(wf);
        let _ = self.evict_lru_idle_worlds(Some(&wf.id));
    }

    pub fn set_active(&self, id: &str) -> Result<Arc<WorkflowEntry>, String> {
        let clean = sanitize_world_id(id);
        let wf = self
            .entries
            .read()
            .get(&clean)
            .cloned()
            .ok_or_else(|| format!("Workflow '{}' not found", clean))?;
        self.ensure_loaded(&wf);
        *self.active_id.write() = clean;
        self.notify_list_changed();
        Ok(wf)
    }

    pub fn save_workflow(&self, id_opt: Option<&str>) -> Result<SavedProjectMeta, String> {
        let wf = self.get_or_create(id_opt, None);
        let (bytes, meta, saved_rev, parts_cnt, refspec_opt) = {
            let reg = self.mods.read();
            let w = wf.world.read();
            let info = w.info();
            let title = wf.title.read().clone();
            let ts = now_unix();
            let bytes = encode_world_ovz_with_mods(&w, Some(&reg))?;
            let meta = SavedProjectMeta {
                id: wf.id.clone(),
                title,
                min_y_limit: info.min_y_limit,
                max_y_limit: info.max_y_limit,
                spawn: info.spawn,
                chunk_count: info.chunk_count,
                non_air_blocks: info.non_air_blocks,
                saved_at: ts,
            };
            (bytes, meta, w.revision, w.parts.len(), w.refspec.clone())
        };
        fs::create_dir_all(&self.projects_dir).map_err(|e| e.to_string())?;
        let bin_path = self.projects_dir.join(format!("{}.ouranix", wf.id));
        let meta_path = self.projects_dir.join(format!("{}.json", wf.id));
        write_file_atomic(&bin_path, &bytes, true)
            .map_err(|e| format!("Save .ouranix failed: {}", e))?;
        let meta_str = serde_json::to_string_pretty(&meta).unwrap_or_default();
        write_file_atomic(&meta_path, meta_str.as_bytes(), true)
            .map_err(|e| format!("Save metadata failed: {}", e))?;
        if let Some(ref spec) = refspec_opt {
            let _ = crate::refspec::save_refspec_to_project(&self.projects_dir, &wf.id, spec);
        }

        // Manual save supersedes any temporary crash-recovery autosave snapshot
        let _ = fs::remove_file(
            self.projects_dir
                .join(format!("{}.autosave.ouranix", wf.id)),
        );
        let _ = fs::remove_file(self.projects_dir.join(format!("{}.autosave.json", wf.id)));

        *wf.last_saved_rev.write() = saved_rev;
        *wf.last_autosave_rev.write() = saved_rev;
        *wf.saved_at.write() = Some(meta.saved_at);
        *wf.updated_at.write() = meta.saved_at;
        *wf.status.write() = "saved".to_string();
        *wf.last_activity.write() = "已原子保存项目快照 (含 .bak 备份)".to_string();
        let _ = self.record_snapshot_bytes(
            &wf.id,
            &bytes,
            meta.non_air_blocks,
            parts_cnt,
            "手动保存",
            "manual",
        );
        self.touch_session_marker(&wf.id, false);
        self.notify_list_changed();
        Ok(meta)
    }

    fn snapshots_dir_for(projects_dir: &Path, clean_id: &str) -> PathBuf {
        projects_dir.join(".snapshots").join(clean_id)
    }

    fn read_snapshot_index_for(projects_dir: &Path, clean_id: &str) -> Vec<WorldSnapshotMeta> {
        let idx_path = Self::snapshots_dir_for(projects_dir, clean_id).join("index.json");
        fs::read_to_string(idx_path)
            .ok()
            .and_then(|s| serde_json::from_str::<Vec<WorldSnapshotMeta>>(&s).ok())
            .unwrap_or_default()
    }

    fn touch_session_marker(&self, wid: &str, clean_shutdown: bool) {
        let now = now_unix();
        let marker = SessionMarker {
            clean_shutdown,
            started_at: now,
            updated_at: now,
            pid: std::process::id(),
            last_world_id: Some(sanitize_world_id(wid)),
        };
        if let Ok(js) = serde_json::to_string_pretty(&marker) {
            let _ = write_file_atomic(
                &self.projects_dir.join(".session_state.json"),
                js.as_bytes(),
                false,
            );
        }
    }

    /// Mark session cleanly closed so next boot will not raise a false crash-recovery prompt.
    pub fn mark_clean_shutdown(&self) {
        let active = self.active_id.read().clone();
        self.touch_session_marker(&active, true);
    }

    pub fn get_crash_recovery(&self) -> Option<CrashRecoveryInfo> {
        self.pending_recovery.read().clone()
    }

    pub fn dismiss_crash_recovery(&self) {
        *self.pending_recovery.write() = None;
    }

    pub fn apply_crash_recovery(&self) -> Result<LoadedWorkflowResult, String> {
        let Some(info) = self.pending_recovery.write().take() else {
            return Err("No pending crash recovery session found".to_string());
        };
        if info.source == "snapshot"
            && let Some(ref sid) = info.snapshot_id
        {
            let (wf, _, dirty) = self.restore_snapshot(Some(&info.world_id), sid)?;
            let _ = self.set_active(&wf.id);
            return Ok((wf, dirty));
        }
        let (wf, dirty) = self.load_workflow(&info.world_id)?;
        let _ = self.set_active(&wf.id);
        Ok((wf, dirty))
    }

    fn record_snapshot_bytes(
        &self,
        clean_id: &str,
        bytes: &[u8],
        non_air_blocks: usize,
        parts_count: usize,
        label: &str,
        kind: &str,
    ) -> Result<WorldSnapshotMeta, String> {
        let dir = Self::snapshots_dir_for(&self.projects_dir, clean_id);
        fs::create_dir_all(&dir).map_err(|e| format!("Failed to create snapshots dir: {e}"))?;
        let ts = now_unix();
        let seq = SNAPSHOT_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let snap_id = format!("snap_{ts}_{seq}");
        let snap_path = dir.join(format!("{snap_id}.ouranix"));
        write_file_atomic(&snap_path, bytes, false)
            .map_err(|e| format!("Failed to write snapshot {snap_id}: {e}"))?;

        let meta = WorldSnapshotMeta {
            id: snap_id,
            world_id: clean_id.to_string(),
            label: if label.trim().is_empty() {
                "手动快照".to_string()
            } else {
                label.trim().to_string()
            },
            kind: kind.to_string(),
            created_at: ts,
            non_air_blocks,
            parts_count,
            bytes: bytes.len(),
        };
        let mut idx = Self::read_snapshot_index_for(&self.projects_dir, clean_id);
        idx.insert(0, meta.clone());
        while idx.len() > MAX_SNAPSHOTS_PER_WORLD {
            // Prefer pruning oldest auto snapshots before manual milestones
            let drop_pos = idx
                .iter()
                .rposition(|s| s.kind == "auto")
                .unwrap_or(idx.len() - 1);
            let dropped = idx.remove(drop_pos);
            let _ = fs::remove_file(dir.join(format!("{}.ouranix", dropped.id)));
        }
        let idx_str = serde_json::to_string_pretty(&idx).unwrap_or_default();
        let _ = write_file_atomic(&dir.join("index.json"), idx_str.as_bytes(), false);
        Ok(meta)
    }

    /// Create an explicit persistent version snapshot for `wid` (survives restarts).
    pub fn create_snapshot(
        &self,
        id_opt: Option<&str>,
        label: &str,
        kind: &str,
    ) -> Result<WorldSnapshotMeta, String> {
        let wf = self.get_or_create(id_opt, None);
        let (bytes, non_air, parts_cnt) = {
            let reg = self.mods.read();
            let w = wf.world.read();
            let info = w.info();
            let bytes = encode_world_ovz_with_mods(&w, Some(&reg))?;
            (bytes, info.non_air_blocks, info.parts_count)
        };
        let meta = self.record_snapshot_bytes(&wf.id, &bytes, non_air, parts_cnt, label, kind)?;
        self.touch_session_marker(&wf.id, false);
        Ok(meta)
    }

    pub fn list_snapshots(&self, id_opt: Option<&str>) -> Vec<WorldSnapshotMeta> {
        let wf = self.get_or_create(id_opt, None);
        Self::read_snapshot_index_for(&self.projects_dir, &wf.id)
    }

    /// Restore a saved cross-session version snapshot into `wid` (recording a safety pre-restore snapshot first).
    pub fn restore_snapshot(
        &self,
        id_opt: Option<&str>,
        snap_id: &str,
    ) -> Result<RestoredSnapshotResult, String> {
        let wf = self.get_or_create(id_opt, None);
        let clean_snap = snap_id
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
            .collect::<String>();
        let idx = Self::read_snapshot_index_for(&self.projects_dir, &wf.id);
        let target_meta = idx
            .into_iter()
            .find(|s| s.id == clean_snap)
            .ok_or_else(|| format!("Snapshot `{snap_id}` not found for world `{}`", wf.id))?;
        let snap_path = Self::snapshots_dir_for(&self.projects_dir, &wf.id)
            .join(format!("{clean_snap}.ouranix"));
        let bytes = fs::read(&snap_path)
            .map_err(|e| format!("Failed to read snapshot `{clean_snap}`: {e}"))?;

        // Take an automatic safety snapshot of current state before overwriting
        if wf.world.read().info().non_air_blocks > 0 {
            let _ = self.create_snapshot(Some(&wf.id), "恢复前自动保护点", "pre_restore");
        }

        let dirty: HashSet<(i32, i32)> = {
            let mut w = wf.world.write();
            let mut prev_chunks: HashSet<(i32, i32)> = w.chunks.keys().copied().collect();
            decode_world_ovz(&mut w, &bytes)?;
            prev_chunks.extend(w.chunks.keys().copied());
            prev_chunks
        };
        self.rehydrate_and_sync_world_heads(&wf);
        // Rehydrate persisted `projects/<world_id>/refspec.json` across sessions if not already embedded
        {
            let mut w = wf.world.write();
            if w.refspec.is_none()
                && let Some(disk_spec) =
                    crate::refspec::load_refspec_from_project(&self.projects_dir, &wf.id)
            {
                w.refspec = Some(disk_spec);
            }
        }
        *wf.loaded.write() = true;
        *wf.updated_at.write() = now_unix();
        *wf.last_activity.write() = format!("已恢复版本快照：{}", target_meta.label);
        self.notify_list_changed();
        Ok((wf, target_meta, dirty))
    }

    /// Background idle crash-recovery autosave pass:
    /// Atomically writes `<id>.autosave.ouranix` for any loaded workflow with unsaved edits
    /// that has been idle for at least `idle_secs`, without overwriting the user's explicit save!
    pub fn run_idle_autosave_pass(&self, idle_secs: u64) -> usize {
        let now = now_unix();
        let entries: Vec<Arc<WorkflowEntry>> = self.entries.read().values().cloned().collect();
        let mut saved_count = 0usize;
        for wf in entries {
            if !*wf.loaded.read() {
                continue;
            }
            let updated_at = *wf.updated_at.read();
            if now.saturating_sub(updated_at) < idle_secs {
                continue;
            }
            let last_saved = *wf.last_saved_rev.read();
            let last_auto = *wf.last_autosave_rev.read();
            let snap_opt = {
                let reg = self.mods.read();
                let w = wf.world.read();
                if w.revision == last_saved || w.revision == last_auto || w.chunks.is_empty() {
                    None
                } else {
                    let info = w.info();
                    let title = wf.title.read().clone();
                    encode_world_ovz_with_mods(&w, Some(&reg))
                        .ok()
                        .map(|bytes| {
                            let meta = SavedProjectMeta {
                                id: wf.id.clone(),
                                title,
                                min_y_limit: info.min_y_limit,
                                max_y_limit: info.max_y_limit,
                                spawn: info.spawn,
                                chunk_count: info.chunk_count,
                                non_air_blocks: info.non_air_blocks,
                                saved_at: now,
                            };
                            (bytes, meta, w.revision)
                        })
                }
            };
            if let Some((bytes, meta, rev)) = snap_opt {
                let bin_path = self
                    .projects_dir
                    .join(format!("{}.autosave.ouranix", wf.id));
                let meta_path = self.projects_dir.join(format!("{}.autosave.json", wf.id));
                let meta_str = serde_json::to_string_pretty(&meta).unwrap_or_default();
                if write_file_atomic(&bin_path, &bytes, false).is_ok()
                    && write_file_atomic(&meta_path, meta_str.as_bytes(), false).is_ok()
                {
                    *wf.last_autosave_rev.write() = rev;
                    saved_count += 1;
                    // Also keep a throttled persistent version snapshot (max 1 auto snapshot per 60s)
                    let existing_snaps = Self::read_snapshot_index_for(&self.projects_dir, &wf.id);
                    let latest_auto_ts = existing_snaps
                        .iter()
                        .find(|s| s.kind == "auto")
                        .map(|s| s.created_at)
                        .unwrap_or(0);
                    if now.saturating_sub(latest_auto_ts) >= 60 {
                        let parts_cnt = wf.world.read().parts.len();
                        let _ = self.record_snapshot_bytes(
                            &wf.id,
                            &bytes,
                            meta.non_air_blocks,
                            parts_cnt,
                            "自动快照",
                            "auto",
                        );
                    }
                    self.touch_session_marker(&wf.id, false);
                }
            }
        }
        let _ = self.evict_lru_idle_worlds(None);
        saved_count
    }

    pub fn load_workflow(&self, id: &str) -> Result<LoadedWorkflow, String> {
        let clean = sanitize_world_id(id);
        let blobs = self.read_best_snapshot_bytes(&clean, false)?;
        let wf = self.get_or_create(Some(&clean), None);
        let mut last_err = String::from("No valid snapshot");
        let mut loaded_dirty: Option<(HashSet<(i32, i32)>, u64)> = None;
        for bytes in blobs {
            let mut w = wf.world.write();
            match decode_world_ovz(&mut w, &bytes) {
                Ok(_) => {
                    loaded_dirty = Some((w.chunks.keys().copied().collect(), w.revision));
                    break;
                }
                Err(e) => last_err = e,
            }
        }
        let (dirty, rev) = loaded_dirty.ok_or(last_err)?;
        self.rehydrate_and_sync_world_heads(&wf);
        // Rehydrate persisted `projects/<world_id>/refspec.json` across sessions if not already embedded
        {
            let mut w = wf.world.write();
            if w.refspec.is_none()
                && let Some(disk_spec) =
                    crate::refspec::load_refspec_from_project(&self.projects_dir, &wf.id)
            {
                w.refspec = Some(disk_spec);
            }
        }
        *wf.loaded.write() = true;
        *wf.last_saved_rev.write() = rev;
        *wf.last_autosave_rev.write() = rev;
        *wf.status.write() = "saved".to_string();
        *wf.updated_at.write() = now_unix();
        *wf.last_activity.write() = "已从保存快照重新加载".to_string();
        self.notify_list_changed();
        Ok((wf, dirty))
    }

    pub fn delete_workflow(&self, id: &str) -> Result<(), String> {
        let clean = sanitize_world_id(id);
        let mut entries = self.entries.write();
        entries.remove(&clean);
        for suffix in [
            ".ouranix",
            ".ouranix.bak",
            ".autosave.ouranix",
            ".ouranos",
            ".ouranos.bak",
            ".autosave.ouranos",
            ".json",
            ".json.bak",
            ".autosave.json",
        ] {
            let _ = fs::remove_file(self.projects_dir.join(format!("{}{}", clean, suffix)));
        }
        let refspec_p = crate::refspec::refspec_disk_path(&self.projects_dir, &clean);
        let _ = fs::remove_file(&refspec_p);
        if let Some(parent) = refspec_p.parent() {
            let _ = fs::remove_dir(parent);
        }

        if entries.is_empty() {
            let def = Arc::new(WorkflowEntry::new(
                "default".to_string(),
                "Ouranix_Realm".to_string(),
                &self.assets_dir,
                Some(&self.mods),
                true,
            ));
            entries.insert("default".to_string(), def);
        }
        let mut act = self.active_id.write();
        if !entries.contains_key(act.as_str()) {
            *act = entries
                .keys()
                .next()
                .cloned()
                .unwrap_or_else(|| "default".to_string());
        }
        drop(act);
        drop(entries);
        self.notify_list_changed();
        Ok(())
    }
}

/// Fast lossless compressed native world snapshot format ("OUR3" with multi-biomes + Zlib payload;
/// backward-compatible reader supports BOTH "OUR2" & "OUR3" snapshots!)
pub fn encode_world_ovz(world: &World) -> Result<Vec<u8>, String> {
    encode_world_ovz_with_mods(world, None)
}

fn encode_core_and_biomes(world: &World, include_biomes: bool) -> Vec<u8> {
    let mut raw = Vec::with_capacity(64 * 1024);
    let name_b = world.name.as_bytes();
    raw.extend_from_slice(&(name_b.len() as u16).to_le_bytes());
    raw.extend_from_slice(name_b);
    raw.extend_from_slice(&world.min_y_limit.to_le_bytes());
    raw.extend_from_slice(&world.max_y_limit.to_le_bytes());
    for s in world.spawn {
        raw.extend_from_slice(&s.to_le_bytes());
    }

    // Block Palette
    raw.extend_from_slice(&(world.palette.id_to_vis.len() as u32).to_le_bytes());
    for vis in &world.palette.id_to_vis {
        let sb = vis.full_spec.as_bytes();
        raw.extend_from_slice(&(sb.len() as u16).to_le_bytes());
        raw.extend_from_slice(sb);
    }

    // Count non-empty sections
    let mut sec_count = 0u32;
    for col in world.chunks.values() {
        for sec in col.sections.values() {
            if sec.non_air > 0 {
                sec_count += 1;
            }
        }
    }
    raw.extend_from_slice(&sec_count.to_le_bytes());
    for (&(cx, cz), col) in &world.chunks {
        for (&sy, sec) in &col.sections {
            if sec.non_air == 0 {
                continue;
            }
            raw.extend_from_slice(&cx.to_le_bytes());
            raw.extend_from_slice(&cz.to_le_bytes());
            raw.extend_from_slice(&sy.to_le_bytes());
            for &id in sec.blocks.iter() {
                raw.extend_from_slice(&id.to_le_bytes());
            }
        }
    }

    if include_biomes {
        // Biome palette + per-chunk 4x4 biome grids
        raw.extend_from_slice(&(world.biome_palette.len() as u16).to_le_bytes());
        for bname in &world.biome_palette {
            let bb = bname.as_bytes();
            raw.extend_from_slice(&(bb.len() as u16).to_le_bytes());
            raw.extend_from_slice(bb);
        }
        raw.extend_from_slice(&(world.chunks.len() as u32).to_le_bytes());
        for (&(cx, cz), col) in &world.chunks {
            raw.extend_from_slice(&cx.to_le_bytes());
            raw.extend_from_slice(&cz.to_le_bytes());
            raw.extend_from_slice(&col.biomes);
        }
    }
    raw
}

fn collect_extension_payloads(
    world: &World,
    mods: Option<&crate::mods::ModRegistry>,
) -> [(u16, Vec<u8>); 9] {
    let be_list: Vec<([i32; 3], &crate::world::BlockEntityData)> = world
        .block_entities
        .iter()
        .map(|(&(x, y, z), d)| ([x, y, z], d))
        .collect();
    let be_json = serde_json::to_vec(&be_list).unwrap_or_default();

    let ann_json = serde_json::to_vec(&world.annotations).unwrap_or_default();
    let disp_json = serde_json::to_vec(&world.display_entities).unwrap_or_default();

    let ver_meta = serde_json::json!({
        "mc_version": world.mc_version.as_str(),
        "mod_loader": world.mod_loader,
    });
    let vm_json = serde_json::to_vec(&ver_meta).unwrap_or_default();

    let mut head_ids: std::collections::BTreeSet<String> =
        world.embedded_custom_heads.keys().cloned().collect();
    for vis in &world.palette.id_to_vis {
        if let Some(after) = vis.full_spec.split("ouranix_head=").nth(1) {
            let hid = after.split([',', ']']).next().unwrap_or("").trim();
            if !hid.is_empty() {
                head_ids.insert(hid.to_string());
            }
        }
    }
    for be in world.block_entities.values() {
        if let Some(ref sk) = be.skull
            && !sk.head_id.trim().is_empty()
        {
            head_ids.insert(crate::custom_heads::sanitize_head_id(&sk.head_id));
        }
    }
    let mut embedded_defs: Vec<&crate::custom_heads::CustomHeadDef> = Vec::new();
    for hid in &head_ids {
        if let Some(def) = mods
            .and_then(|m| m.custom_heads.get(hid))
            .map(|rh| &rh.def)
            .or_else(|| world.embedded_custom_heads.get(hid))
        {
            embedded_defs.push(def);
        }
    }
    let heads_json = if embedded_defs.is_empty() {
        Vec::new()
    } else {
        serde_json::to_vec(&embedded_defs).unwrap_or_default()
    };

    let ve_json = if world.vanilla_entities.is_empty() {
        Vec::new()
    } else {
        serde_json::to_vec(&world.vanilla_entities).unwrap_or_default()
    };

    let compact_parts: Vec<crate::world::WorldPartRecord> = world
        .parts
        .values()
        .map(|p| crate::world::WorldPartRecord {
            restore_deltas: Vec::new(),
            ..p.clone()
        })
        .collect();
    let parts_json = if compact_parts.is_empty() {
        Vec::new()
    } else {
        serde_json::to_vec(&compact_parts).unwrap_or_default()
    };

    let variants_json = if world.variants.is_empty() && world.active_variant_id.is_none() {
        Vec::new()
    } else {
        serde_json::to_vec(&serde_json::json!({
            "active_variant_id": world.active_variant_id,
            "variants": world.variants,
        }))
        .unwrap_or_default()
    };

    let refspec_json = match world.refspec {
        Some(ref spec) => serde_json::to_vec(spec).unwrap_or_default(),
        None => Vec::new(),
    };

    [
        (OVZ_TLV_BLOCK_ENTITIES, be_json),
        (OVZ_TLV_ANNOTATIONS, ann_json),
        (OVZ_TLV_DISPLAY_ENTITIES, disp_json),
        (OVZ_TLV_VERSION_META, vm_json),
        (OVZ_TLV_EMBEDDED_HEADS, heads_json),
        (OVZ_TLV_VANILLA_ENTITIES, ve_json),
        (OVZ_TLV_PARTS, parts_json),
        (OVZ_TLV_VARIANTS, variants_json),
        (OVZ_TLV_REFSPEC, refspec_json),
    ]
}

pub fn encode_world_ovz_with_mods(
    world: &World,
    mods: Option<&crate::mods::ModRegistry>,
) -> Result<Vec<u8>, String> {
    let mut raw = encode_core_and_biomes(world, true);
    for (_, payload) in collect_extension_payloads(world, mods) {
        raw.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        raw.extend_from_slice(&payload);
    }

    let mut enc = ZlibEncoder::new(Vec::new(), Compression::fast());
    enc.write_all(&raw).map_err(|e| e.to_string())?;
    let comp = enc.finish().map_err(|e| e.to_string())?;
    let mut out = Vec::with_capacity(4 + comp.len());
    out.extend_from_slice(b"OUR3");
    out.extend_from_slice(&comp);
    Ok(out)
}

/// Explicit `formatVersion = 5` Tagged TLV `.ouranix` container (`OUR4` + `u16 format_version` +
/// `u16 flags` + zlib payload with `[u32 tlv_count] ([u16 tag][u32 len][bytes])*`).
/// Decoders skip unknown TLV tags cleanly for forward compatibility without sequential tail coupling.
pub fn encode_world_ovz_v5(
    world: &World,
    mods: Option<&crate::mods::ModRegistry>,
) -> Result<Vec<u8>, String> {
    encode_world_ovz_v5_with_extra_tlvs(world, mods, &[])
}

/// Same as `encode_world_ovz_v5`, allowing callers/tests to append extra custom TLV records
/// (e.g. verifying forward-compatible unknown-tag skipping).
pub fn encode_world_ovz_v5_with_extra_tlvs(
    world: &World,
    mods: Option<&crate::mods::ModRegistry>,
    extra_tlvs: &[(u16, &[u8])],
) -> Result<Vec<u8>, String> {
    let mut raw = encode_core_and_biomes(world, true);
    let core_tlvs = collect_extension_payloads(world, mods);
    let non_empty: Vec<(u16, &[u8])> = core_tlvs
        .iter()
        .filter(|(_, p)| !p.is_empty())
        .map(|(t, p)| (*t, p.as_slice()))
        .chain(extra_tlvs.iter().copied())
        .collect();
    raw.extend_from_slice(&(non_empty.len() as u32).to_le_bytes());
    for (tag, payload) in non_empty {
        raw.extend_from_slice(&tag.to_le_bytes());
        raw.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        raw.extend_from_slice(payload);
    }

    let mut enc = ZlibEncoder::new(Vec::new(), Compression::fast());
    enc.write_all(&raw).map_err(|e| e.to_string())?;
    let comp = enc.finish().map_err(|e| e.to_string())?;
    let mut out = Vec::with_capacity(8 + comp.len());
    out.extend_from_slice(b"OUR4");
    out.extend_from_slice(&OVZ_FORMAT_VERSION_V5.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes()); // reserved flags
    out.extend_from_slice(&comp);
    Ok(out)
}

fn apply_ovz_extension_payload(world: &mut World, tag: u16, slice: &[u8]) {
    if slice.is_empty() {
        return;
    }
    match tag {
        OVZ_TLV_BLOCK_ENTITIES => {
            if let Ok(list) =
                serde_json::from_slice::<Vec<([i32; 3], crate::world::BlockEntityData)>>(slice)
            {
                for (p, data) in list {
                    world.block_entities.insert((p[0], p[1], p[2]), data);
                }
            }
        }
        OVZ_TLV_ANNOTATIONS => {
            if let Ok(anns) = serde_json::from_slice::<Vec<crate::world::SpatialAnnotation>>(slice)
            {
                world.annotations = anns;
            }
        }
        OVZ_TLV_DISPLAY_ENTITIES => {
            if let Ok(disps) = serde_json::from_slice::<Vec<crate::world::DisplayEntity>>(slice) {
                world.display_entities = disps;
            }
        }
        OVZ_TLV_VERSION_META => {
            if let Ok(vm) = serde_json::from_slice::<serde_json::Value>(slice) {
                if let Some(vs) = vm.get("mc_version").and_then(|v| v.as_str())
                    && let Ok(parsed) = crate::mc_version::McVersion::parse(vs)
                {
                    world.mc_version = parsed;
                    world.palette.target_version = parsed;
                }
                if let Some(ld) = vm.get("mod_loader").and_then(|v| v.as_str()) {
                    world.mod_loader = crate::mc_version::normalize_mod_loader(ld);
                }
            }
        }
        OVZ_TLV_EMBEDDED_HEADS => {
            if let Ok(defs) =
                serde_json::from_slice::<Vec<crate::custom_heads::CustomHeadDef>>(slice)
            {
                for def in defs {
                    if !def.id.is_empty() && def.decode_faces().is_ok() {
                        world.embedded_custom_heads.insert(def.id.clone(), def);
                    }
                }
            }
        }
        OVZ_TLV_VANILLA_ENTITIES => {
            if let Ok(ves) = serde_json::from_slice::<Vec<crate::world::VanillaEntity>>(slice) {
                world.vanilla_entities = ves;
            }
        }
        OVZ_TLV_PARTS => {
            if let Ok(plist) = serde_json::from_slice::<Vec<crate::world::WorldPartRecord>>(slice) {
                world.parts.clear();
                for p in plist {
                    if !p.part_id.trim().is_empty() {
                        world.parts.insert(p.part_id.clone(), p);
                    }
                }
            }
        }
        OVZ_TLV_VARIANTS => {
            if let Ok(val) = serde_json::from_slice::<serde_json::Value>(slice) {
                world.active_variant_id = val
                    .get("active_variant_id")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string());
                if let Some(arr) = val.get("variants")
                    && let Ok(list) =
                        serde_json::from_value::<Vec<crate::variants::DesignVariant>>(arr.clone())
                {
                    world.variants = list;
                }
            }
        }
        OVZ_TLV_REFSPEC => {
            if let Ok(mut spec) = serde_json::from_slice::<crate::refspec::RefSpec>(slice) {
                if spec.refspec_sha256.trim().is_empty() {
                    spec.refspec_sha256 = spec.compute_hash();
                }
                world.refspec = Some(spec);
            }
        }
        _ => {
            // Forward compatibility: silently skip unknown future TLV tags in v5+ containers.
        }
    }
}

pub fn decode_world_ovz(world: &mut World, data: &[u8]) -> Result<usize, String> {
    let fmt_ver = inspect_ovz_format_version(data)?;
    let has_biomes = fmt_ver >= 3;
    let is_v5_tlv = fmt_ver >= OVZ_FORMAT_VERSION_V5;
    let zlib_offset = if is_v5_tlv { 8usize } else { 4usize };
    let raw = crate::io_guard::read_zlib_bounded(
        &data[zlib_offset..],
        crate::io_guard::MAX_DECOMPRESSED_WORLD_SNAP_BYTES,
        "ouranix_snapshot",
    )?;

    let mut off = 0usize;
    let ru16 = |b: &[u8], o: &mut usize| -> Result<u16, String> {
        if *o + 2 > b.len() {
            return Err("EOF u16".into());
        }
        let v = u16::from_le_bytes([b[*o], b[*o + 1]]);
        *o += 2;
        Ok(v)
    };
    let ru32 = |b: &[u8], o: &mut usize| -> Result<u32, String> {
        if *o + 4 > b.len() {
            return Err("EOF u32".into());
        }
        let v = u32::from_le_bytes([b[*o], b[*o + 1], b[*o + 2], b[*o + 3]]);
        *o += 4;
        Ok(v)
    };
    let ri32 = |b: &[u8], o: &mut usize| -> Result<i32, String> { Ok(ru32(b, o)? as i32) };

    let nlen = ru16(&raw, &mut off)? as usize;
    if off + nlen > raw.len() {
        return Err("EOF name".into());
    }
    let name = String::from_utf8_lossy(&raw[off..off + nlen]).into_owned();
    off += nlen;
    let min_y = ri32(&raw, &mut off)?;
    let max_y = ri32(&raw, &mut off)?;
    let sp0 = ri32(&raw, &mut off)?;
    let sp1 = ri32(&raw, &mut off)?;
    let sp2 = ri32(&raw, &mut off)?;

    world.reset(name, min_y, max_y);
    world.spawn = [sp0, sp1, sp2];

    let pcount = ru32(&raw, &mut off)? as usize;
    let mut raw_specs: Vec<String> = Vec::with_capacity(pcount);
    for _ in 0..pcount {
        let slen = ru16(&raw, &mut off)? as usize;
        if off + slen > raw.len() {
            return Err("EOF palette".into());
        }
        let spec = std::str::from_utf8(&raw[off..off + slen]).unwrap_or("minecraft:air");
        off += slen;
        raw_specs.push(spec.to_string());
    }

    let sec_count = ru32(&raw, &mut off)? as usize;
    let sec_stride = 12usize + SECTION_LEN * 2;
    let sec_bytes = sec_count
        .checked_mul(sec_stride)
        .ok_or_else(|| "Section byte size overflow".to_string())?;
    if off.checked_add(sec_bytes).is_none_or(|end| end > raw.len()) {
        return Err("EOF section data".into());
    }

    // Pre-scan the optional version metadata (OUR3 sequential tail or OUR4 v5 TLV tag `0x0004`)
    // BEFORE normalizing the block palette so saved MC 1.20.1 / 1.21.1 worlds never suffer premature 1.21.11 normalization!
    let mut target_ver = crate::mc_version::McVersion::V1_21_11;
    let mut target_loader = "vanilla".to_string();
    if has_biomes {
        let mut p = off + sec_bytes;
        if p + 2 <= raw.len()
            && let Ok(bcount) = ru16(&raw, &mut p)
        {
            let mut ok = true;
            for _ in 0..bcount {
                match ru16(&raw, &mut p) {
                    Ok(blen) if p + (blen as usize) <= raw.len() => p += blen as usize,
                    _ => {
                        ok = false;
                        break;
                    }
                }
            }
            if ok
                && p + 4 <= raw.len()
                && let Ok(ccount) = ru32(&raw, &mut p)
            {
                let cbytes = (ccount as usize).saturating_mul(24);
                if p.checked_add(cbytes).is_some_and(|end| end <= raw.len()) {
                    p += cbytes;
                    let mut vm_slice: Option<&[u8]> = None;
                    if is_v5_tlv {
                        if p + 4 <= raw.len()
                            && let Ok(tlv_count) = ru32(&raw, &mut p)
                        {
                            for _ in 0..tlv_count {
                                let (Ok(tag), Ok(tlen)) = (ru16(&raw, &mut p), ru32(&raw, &mut p))
                                else {
                                    break;
                                };
                                let tlen = tlen as usize;
                                if p.checked_add(tlen).is_none_or(|end| end > raw.len()) {
                                    break;
                                }
                                if tag == OVZ_TLV_VERSION_META {
                                    vm_slice = Some(&raw[p..p + tlen]);
                                    break;
                                }
                                p += tlen;
                            }
                        }
                    } else {
                        // OUR3: skip 3 optional sequential JSON tails: block_entities, annotations, display_entities
                        for _ in 0..3 {
                            if p + 4 <= raw.len() {
                                if let Ok(tlen) = ru32(&raw, &mut p) {
                                    p = p.saturating_add(tlen as usize).min(raw.len());
                                } else {
                                    ok = false;
                                    break;
                                }
                            } else {
                                ok = false;
                                break;
                            }
                        }
                        if ok
                            && p + 4 <= raw.len()
                            && let Ok(vm_len) = ru32(&raw, &mut p)
                        {
                            let vlen = vm_len as usize;
                            if vlen > 0 && p + vlen <= raw.len() {
                                vm_slice = Some(&raw[p..p + vlen]);
                            }
                        }
                    }
                    if let Some(slice) = vm_slice
                        && let Ok(vm) = serde_json::from_slice::<serde_json::Value>(slice)
                    {
                        if let Some(vs) = vm.get("mc_version").and_then(|v| v.as_str())
                            && let Ok(parsed) = crate::mc_version::McVersion::parse(vs)
                        {
                            target_ver = parsed;
                        }
                        if let Some(ld) = vm.get("mod_loader").and_then(|v| v.as_str()) {
                            target_loader = crate::mc_version::normalize_mod_loader(ld);
                        }
                    }
                }
            }
        }
    }
    world.mc_version = target_ver;
    world.palette.target_version = target_ver;
    world.mod_loader = target_loader;

    let mut remap: Vec<u16> = Vec::with_capacity(raw_specs.len());
    for spec in &raw_specs {
        remap.push(world.palette.get_or_insert(spec));
    }

    let mut total_blocks = 0usize;
    for _ in 0..sec_count {
        let cx = ri32(&raw, &mut off)?;
        let cz = ri32(&raw, &mut off)?;
        let sy = ri32(&raw, &mut off)?;
        if off + SECTION_LEN * 2 > raw.len() {
            return Err("EOF section data".into());
        }
        let mut sec = Section16::new_empty();
        for i in 0..SECTION_LEN {
            let old_id = u16::from_le_bytes([raw[off], raw[off + 1]]) as usize;
            off += 2;
            let new_id = *remap.get(old_id).unwrap_or(&0);
            if new_id != 0 {
                sec.blocks[i] = new_id;
                sec.non_air += 1;
                total_blocks += 1;
            }
        }
        if sec.non_air > 0 {
            let col = world.chunks.entry((cx, cz)).or_default();
            col.non_air += sec.non_air as usize;
            col.sections.insert(sy, sec);
        }
    }

    if has_biomes && off + 2 <= raw.len() {
        let bcount = ru16(&raw, &mut off)? as usize;
        let mut b_remap: Vec<u8> = Vec::with_capacity(bcount);
        for _ in 0..bcount {
            let blen = ru16(&raw, &mut off)? as usize;
            if off + blen > raw.len() {
                break;
            }
            let bname = std::str::from_utf8(&raw[off..off + blen]).unwrap_or("minecraft:plains");
            off += blen;
            b_remap.push(world.get_or_insert_biome(bname));
        }
        if off + 4 <= raw.len() {
            let ccount = ru32(&raw, &mut off)? as usize;
            for _ in 0..ccount {
                if off + 24 > raw.len() {
                    break;
                }
                let cx = ri32(&raw, &mut off)?;
                let cz = ri32(&raw, &mut off)?;
                let mut grid = [0u8; 16];
                for i in 0..16 {
                    let old_b = raw[off + i] as usize;
                    grid[i] = *b_remap.get(old_b).unwrap_or(&0);
                }
                off += 16;
                if let Some(col) = world.chunks.get_mut(&(cx, cz)) {
                    col.biomes = grid;
                }
            }
        }
        if is_v5_tlv {
            if off + 4 <= raw.len() {
                let tlv_count = ru32(&raw, &mut off)? as usize;
                for _ in 0..tlv_count {
                    let tag = ru16(&raw, &mut off)?;
                    let tlen = ru32(&raw, &mut off)? as usize;
                    if off.checked_add(tlen).is_none_or(|end| end > raw.len()) {
                        return Err(format!(
                            "Truncated OUR4 v5 TLV payload for tag 0x{:04x}",
                            tag
                        ));
                    }
                    apply_ovz_extension_payload(world, tag, &raw[off..off + tlen]);
                    off += tlen;
                }
            }
        } else {
            let sequential_tags = [
                OVZ_TLV_BLOCK_ENTITIES,
                OVZ_TLV_ANNOTATIONS,
                OVZ_TLV_DISPLAY_ENTITIES,
                OVZ_TLV_VERSION_META,
                OVZ_TLV_EMBEDDED_HEADS,
                OVZ_TLV_VANILLA_ENTITIES,
                OVZ_TLV_PARTS,
                OVZ_TLV_VARIANTS,
                OVZ_TLV_REFSPEC,
            ];
            for tag in sequential_tags {
                if off + 4 > raw.len() {
                    break;
                }
                let tlen = ru32(&raw, &mut off)? as usize;
                if tlen > 0 && off.checked_add(tlen).is_some_and(|end| end <= raw.len()) {
                    apply_ovz_extension_payload(world, tag, &raw[off..off + tlen]);
                }
                off = off.saturating_add(tlen).min(raw.len());
            }
        }
    }
    world.revision = world.revision.wrapping_add(1);
    Ok(total_blocks)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mc_version::McVersion;
    use std::path::Path;

    #[test]
    fn test_our3_decode_reads_mc_version_before_palette() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let mut src = World::new(&assets);
        src.set_mc_version(McVersion::V1_20_1, false);
        src.mod_loader = "forge".to_string();

        let grass_id = src.palette.get_or_insert("short_grass");
        let chain_id = src.palette.get_or_insert("iron_chain[axis=y]");
        assert_eq!(src.palette.vis(grass_id).full_spec, "minecraft:grass");
        assert_eq!(
            src.palette.vis(chain_id).full_spec,
            "minecraft:chain[axis=y]"
        );
        src.set_id(0, 64, 0, grass_id);
        src.set_id(1, 64, 0, chain_id);

        let bytes = encode_world_ovz(&src).expect("encode OUR3");

        // Decode into a brand-new default (1.21.11) world
        let mut dst = World::new(&assets);
        assert_eq!(dst.mc_version, McVersion::V1_21_11);
        let count = decode_world_ovz(&mut dst, &bytes).expect("decode OUR3");
        assert_eq!(count, 2);
        assert_eq!(dst.mc_version, McVersion::V1_20_1);
        assert_eq!(dst.palette.target_version, McVersion::V1_20_1);
        assert_eq!(dst.mod_loader, "forge");

        let g_spec = &dst.palette.vis(dst.get_id(0, 64, 0)).full_spec;
        let c_spec = &dst.palette.vis(dst.get_id(1, 64, 0)).full_spec;
        assert_eq!(
            g_spec, "minecraft:grass",
            "1.20.1 grass must NOT turn into grass_block or short_grass on reload"
        );
        assert_eq!(
            c_spec, "minecraft:chain[axis=y]",
            "1.20.1 chain must NOT turn into iron_chain on reload"
        );
    }

    #[test]
    fn test_atomic_save_bak_recovery_and_idle_autosave() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let tmp_proj = std::env::temp_dir().join("ouranix_test_v010_projects");
        let tmp_mods = std::env::temp_dir().join("ouranix_test_v010_mods");
        let _ = fs::remove_dir_all(&tmp_proj);
        let _ = fs::remove_dir_all(&tmp_mods);
        fs::create_dir_all(&tmp_proj).unwrap();
        fs::create_dir_all(&tmp_mods).unwrap();

        let mods = Arc::new(crate::lock_order::ModsRwLock::new(
            crate::mods::ModRegistry::init(assets.clone(), tmp_mods.clone()),
        ));
        let mgr = WorkflowManager::init(assets.clone(), tmp_proj.clone(), mods.clone());
        let wf = mgr.get_or_create(Some("alpha"), Some("Alpha"));
        {
            let mut w = wf.world.write();
            let b = w.palette.get_or_insert("gold_block");
            w.set_id(1, 64, 1, b);
        }
        // Save #1 -> creates alpha.ouranix
        mgr.save_workflow(Some("alpha")).unwrap();
        assert!(tmp_proj.join("alpha.ouranix").is_file());

        // Modify + Save #2 -> creates alpha.ouranix.bak containing Save #1!
        {
            let mut w = wf.world.write();
            let b2 = w.palette.get_or_insert("emerald_block");
            w.set_id(2, 64, 2, b2);
        }
        mgr.save_workflow(Some("alpha")).unwrap();
        assert!(tmp_proj.join("alpha.ouranix.bak").is_file());

        // Simulate corrupt primary file -> load_workflow MUST recover cleanly from .bak!
        fs::write(tmp_proj.join("alpha.ouranix"), b"CORRUPTED_BYTES").unwrap();
        let (wf_rec, _) = mgr.load_workflow("alpha").unwrap();
        {
            let w = wf_rec.world.read();
            assert_eq!(w.palette.vis(w.get_id(1, 64, 1)).base_name, "gold_block");
        }

        // Modify again and trigger idle autosave pass with idle_secs = 0
        {
            let mut w = wf_rec.world.write();
            let b3 = w.palette.get_or_insert("diamond_block");
            w.set_id(3, 64, 3, b3);
        }
        let auto_n = mgr.run_idle_autosave_pass(0);
        assert_eq!(auto_n, 1);
        assert!(tmp_proj.join("alpha.autosave.ouranix").is_file());

        // Fresh WorkflowManager restart MUST recover the autosave snapshot cleanly!
        let mgr2 = WorkflowManager::init(assets, tmp_proj.clone(), mods);
        let wf2 = mgr2.get_or_create(Some("alpha"), None);
        {
            let w = wf2.world.read();
            assert_eq!(w.palette.vis(w.get_id(3, 64, 3)).base_name, "diamond_block");
        }

        let _ = fs::remove_dir_all(&tmp_proj);
        let _ = fs::remove_dir_all(&tmp_mods);
    }

    #[test]
    fn test_our3_embedded_custom_heads_survive_empty_library_and_mesh_for_webgl() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let tmp_root_a = std::env::temp_dir().join("ouranix_test_heads_a");
        let tmp_root_b = std::env::temp_dir().join("ouranix_test_heads_b");
        let _ = fs::remove_dir_all(&tmp_root_a);
        let _ = fs::remove_dir_all(&tmp_root_b);
        let proj_a = tmp_root_a.join("projects");
        let mods_a = tmp_root_a.join("mods");
        let mods_b = tmp_root_b.join("mods");
        fs::create_dir_all(&proj_a).unwrap();
        fs::create_dir_all(&mods_a).unwrap();
        fs::create_dir_all(&mods_b).unwrap();

        // 1. Machine A: paint a 2-layer 3D custom head, place it, and save `.ouranix`
        let reg_a = Arc::new(crate::lock_order::ModsRwLock::new(
            crate::mods::ModRegistry::init(assets.clone(), mods_a),
        ));
        let head_def = crate::custom_heads::parse_custom_head_from_args(&serde_json::json!({
            "head_id": "test_jade_lantern",
            "custom_name": "测试翡翠宫灯",
            "material": "emissive",
            "emissive": true,
            "palette": { "G": "#f0c243", "J": "#2d9c82", "W": "#fff7d6", ".": "transparent" },
            "faces": { "all": ["GGGGGGGG", "GJJJJJJG", "GJWWWWJG", "GJWWWWJG", "GJWWWWJG", "GJWWWWJG", "GJJJJJJG", "GGGGGGGG"] },
            "hat_faces": { "front": ["GGGGGGGG", "G......G", "........", "........", "........", "........", "G......G", "GGGGGGGG"] }
        }))
        .expect("parse custom head");
        {
            let mut m = reg_a.write();
            m.register_custom_head(head_def, true)
                .expect("register head");
        }
        let mgr_a = WorkflowManager::init(assets.clone(), proj_a.clone(), reg_a.clone());
        let wf_a = mgr_a.get_or_create(Some("head_room"), Some("Head Room"));
        {
            let m = reg_a.read();
            let mut w = wf_a.world.write();
            w.palette.sync_from_mods(&m);
            let bid = w
                .palette
                .get_or_insert("minecraft:player_head[rotation=2,ouranix_head=test_jade_lantern]");
            w.set_id(2, 65, 2, bid);
        }
        mgr_a
            .save_workflow(Some("head_room"))
            .expect("save head_room");

        // 2. Machine B: brand-new empty `library/custom_heads/` (0 persisted heads on disk!), open same `.ouranix`!
        let reg_b = Arc::new(crate::lock_order::ModsRwLock::new(
            crate::mods::ModRegistry::init(assets.clone(), mods_b),
        ));
        assert_eq!(reg_b.read().custom_heads.len(), 0);
        let mgr_b = WorkflowManager::init(assets, proj_a.clone(), reg_b.clone());
        let wf_b = mgr_b.get_or_create(Some("head_room"), None);

        // Embedded custom head MUST auto-rehydrate into ModRegistry & World palette & OCH2 WebGL2 chunk mesh!
        let (head_tiles, atlas_ver) = {
            let m = reg_b.read();
            let rh = m.custom_heads.get("test_jade_lantern").expect(
                "embedded custom head must auto-rehydrate on load even with empty library/",
            );
            assert!(rh.hat_tiles.is_some(), "3D hat layer must be preserved");
            (rh.face_tiles, m.atlas_version)
        };
        assert!(
            atlas_ver >= 2,
            "atlas_version must bump when embedded heads load"
        );

        let w_b = wf_b.world.read();
        let vis = w_b.palette.vis(w_b.get_id(2, 65, 2));
        assert_eq!(vis.side_tile, head_tiles[crate::custom_heads::HEAD_FRONT]);
        assert!(vis.emissive);
        let bm = vis
            .baked_model
            .as_ref()
            .expect("head must have 3D baked_model");
        assert!(
            bm.boxes.len() > 1,
            "head must include core cube + 3D extruded hat relief boxes"
        );

        // Verify binary OCH2 WebGL2 mesh contains the custom head's dynamic tile index & hi-res UV flag (bit0|bit4 = 17)
        let bin = crate::mesher::mesh_chunk_binary(&w_b, 0, 0);
        assert_eq!(&bin[0..4], b"OCH2");
        let op_verts = u32::from_le_bytes([bin[16], bin[17], bin[18], bin[19]]) as usize;
        assert!(op_verts >= 24);
        let mut saw_custom_tile = false;
        for vi in 0..op_verts {
            let base = 24 + vi * 16;
            let tile = u16::from_le_bytes([bin[base + 10], bin[base + 11]]);
            let flag = u16::from_le_bytes([bin[base + 14], bin[base + 15]]);
            if tile == head_tiles[crate::custom_heads::HEAD_FRONT] && (flag & 17) == 17 {
                saw_custom_tile = true;
                break;
            }
        }
        assert!(
            saw_custom_tile,
            "OCH2 mesh must emit custom head dynamic tile + hi-res UV flag for WebGL2!"
        );

        let _ = fs::remove_dir_all(&tmp_root_a);
        let _ = fs::remove_dir_all(&tmp_root_b);
    }

    #[test]
    fn test_lru_world_eviction_transparent_reload_and_scoped_undo() {
        let tmp = std::env::temp_dir().join(format!("ouranix_lru_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let mods = Arc::new(crate::lock_order::ModsRwLock::new(
            crate::mods::ModRegistry::init(assets.clone(), tmp.join("mods")),
        ));
        let mgr = WorkflowManager::init(assets, tmp.join("projects"), mods);
        // Cap resident worlds at 2 and undo stack at 4
        mgr.set_memory_limits(2, 4);

        let wf_a = mgr.get_or_create(Some("world_a"), Some("World A"));
        {
            let mut w = wf_a.world.write();
            let stone = w.palette.get_or_insert("stone_bricks");
            let gold = w.palette.get_or_insert("gold_block");
            w.begin_tx("tower_base", false);
            for x in 0..=3 {
                w.set_id(x, 64, 0, stone);
            }
            w.commit_tx();
            let diff1 = w
                .last_diff_summary()
                .cloned()
                .expect("diff_summary recorded");
            assert_eq!(diff1.changed_voxels, 4);
            assert_eq!(diff1.bbox, Some([0, 64, 0, 3, 64, 0]));
            assert_eq!(diff1.material_deltas[0], ("stone_bricks".to_string(), 4));

            w.begin_tx("gold_trim", false);
            for x in 10..=12 {
                w.set_id(x, 64, 0, gold);
            }
            w.commit_tx();

            // Scoped bbox undo on ONLY [10..12] leaves tower_base [0..3] intact!
            let (lbl, rev, _) = w
                .undo_in_bbox([10, 64, 0, 12, 64, 0], None, 1)
                .expect("bbox undo");
            assert_eq!(lbl, "gold_trim");
            assert_eq!(rev, 3);
            assert_eq!(w.get_id(11, 64, 0), 0);
            assert_eq!(w.get_id(1, 64, 0), stone);

            // Scoped label undo on buried "tower_base" reverts [0..3]!
            let (lbl2, rev2, _) = w.undo_by_label("tower_base").expect("label undo");
            assert_eq!(lbl2, "tower_base");
            assert_eq!(rev2, 4);
            assert_eq!(w.get_id(1, 64, 0), 0);

            // Place marker block to verify LRU disk offload + lazy reload preserves world contents!
            w.begin_tx("marker", false);
            w.set_id(5, 70, 5, gold);
            w.commit_tx();
        }
        // Switch active to world_b, then create world_c -> forces LRU eviction of world_a (resident cap = 2)!
        let wf_b = mgr.get_or_create(Some("world_b"), Some("World B"));
        let _ = mgr.set_active("world_b");
        {
            let mut w = wf_b.world.write();
            let b = w.palette.get_or_insert("oak_planks");
            w.set_id(0, 64, 0, b);
        }
        let _wf_c = mgr.get_or_create(Some("world_c"), Some("World C"));
        assert!(
            mgr.resident_world_count() <= 2,
            "Resident world count must stay <= 2, got {}",
            mgr.resident_world_count()
        );
        assert!(
            !*wf_a.loaded.read(),
            "Idle LRU world_a should have been evicted from RAM!"
        );
        assert!(
            wf_a.world.read().chunks.is_empty(),
            "Evicted world_a chunks must be freed from RAM!"
        );

        // Transparent lazy reload on next access restores the exact marker block!
        let wf_a_reloaded = mgr.get_or_create(Some("world_a"), None);
        assert!(
            *wf_a_reloaded.loaded.read(),
            "world_a must transparently reload on access"
        );
        let w = wf_a_reloaded.world.read();
        assert_eq!(w.palette.vis(w.get_id(5, 70, 5)).base_name, "gold_block");

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_snapshots_and_crash_recovery_roundtrip() {
        let tmp =
            std::env::temp_dir().join(format!("ouranix_snap_recovery_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let mods = Arc::new(crate::lock_order::ModsRwLock::new(
            crate::mods::ModRegistry::init_with_auto_mc_jar(
                assets.clone(),
                tmp.join("mods"),
                false,
            ),
        ));

        // Session 1: build v1, take manual snapshot, mutate to v2, run autosave, then simulate crash (no mark_clean_shutdown!)
        {
            let mgr = WorkflowManager::init(assets.clone(), tmp.join("projects"), mods.clone());
            assert!(mgr.get_crash_recovery().is_none());
            let wf = mgr.get_or_create(Some("castle"), Some("Castle"));
            {
                let mut w = wf.world.write();
                let stone = w.palette.get_or_insert("stone_bricks");
                w.begin_tx("v1", false);
                w.set_id(0, 64, 0, stone);
                w.commit_tx();
            }
            let snap1 = mgr
                .create_snapshot(Some("castle"), "城墙初版", "manual")
                .unwrap();
            assert_eq!(snap1.non_air_blocks, 1);
            {
                let mut w = wf.world.write();
                let gold = w.palette.get_or_insert("gold_block");
                w.begin_tx("v2", false);
                w.set_id(1, 64, 0, gold);
                w.commit_tx();
            }
            *wf.updated_at.write() = 1;
            assert_eq!(mgr.run_idle_autosave_pass(0), 1);

            // Restore snap1 -> reverts gold_block while creating a pre_restore safety snapshot!
            let (_, restored, _) = mgr.restore_snapshot(Some("castle"), &snap1.id).unwrap();
            assert_eq!(restored.label, "城墙初版");
            assert_eq!(wf.world.read().get_id(1, 64, 0), 0);
            assert!(mgr.list_snapshots(Some("castle")).len() >= 2);
            // Drop mgr WITHOUT calling mark_clean_shutdown() to simulate process crash!
        }

        // Session 2: restarts and detects crash recovery candidate from previous session!
        {
            let mgr2 = WorkflowManager::init(assets.clone(), tmp.join("projects"), mods.clone());
            let rec = mgr2
                .get_crash_recovery()
                .expect("Should detect ungraceful shutdown recovery candidate");
            assert_eq!(rec.world_id, "castle");
            let (wf_rec, dirty) = mgr2.apply_crash_recovery().unwrap();
            assert_eq!(wf_rec.id, "castle");
            assert!(!dirty.is_empty());
            assert!(mgr2.get_crash_recovery().is_none());
            // Graceful shutdown clears flag so session 3 shows NO recovery prompt!
            mgr2.mark_clean_shutdown();
        }

        // Session 3: clean restart -> zero crash recovery prompt!
        {
            let mgr3 = WorkflowManager::init(assets.clone(), tmp.join("projects"), mods.clone());
            assert!(mgr3.get_crash_recovery().is_none());
        }

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_safe_mode_isolates_corrupted_worlds_without_blocking_boot() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let tmp =
            std::env::temp_dir().join(format!("ouranix_safe_mode_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let proj_dir = tmp.join("projects");
        fs::create_dir_all(&proj_dir).unwrap();
        let mods = Arc::new(crate::lock_order::ModsRwLock::new(
            crate::mods::ModRegistry::init_safe_mode(assets.clone(), tmp.join("mods")),
        ));

        // Save 1 healthy world first
        {
            let mgr = WorkflowManager::init(assets.clone(), proj_dir.clone(), mods.clone());
            let wf = mgr.get_or_create(Some("healthy_keep"), Some("Healthy Keep"));
            {
                let mut w = wf.world.write();
                let st = w.palette.get_or_insert("stone_bricks");
                w.set_id(0, 64, 0, st);
            }
            mgr.save_workflow(Some("healthy_keep")).unwrap();
            mgr.mark_clean_shutdown();
        }

        // Plant corrupted files: invalid .ouranix, truncated .json, corrupted .session_state.json
        fs::write(proj_dir.join("corrupted_bin.ouranix"), b"CORRUPTED_BYTES").unwrap();
        fs::write(
            proj_dir.join("corrupted_bin.json"),
            r#"{"id":"corrupted_bin","title":"Broken","min_y_limit":-64,"max_y_limit":320,"spawn":[0,64,0],"chunk_count":1,"non_air_blocks":5,"saved_at":100}"#,
        )
        .unwrap();
        fs::write(proj_dir.join("corrupted_meta.json"), b"{bad json").unwrap();
        fs::write(proj_dir.join(".session_state.json"), b"not json").unwrap();

        // Boot in Safe Mode: must succeed, isolate corrupted files, keep healthy_keep intact, and activate fresh default!
        let mgr_safe = WorkflowManager::init_with_safe_mode(
            assets.clone(),
            proj_dir.clone(),
            mods.clone(),
            true,
        );
        assert!(mgr_safe.is_safe_mode());
        let corrupted = mgr_safe.corrupted_worlds();
        assert!(
            corrupted.len() >= 3,
            "Expected >= 3 corrupted files reported, got {:?}",
            corrupted
        );
        assert_eq!(*mgr_safe.active_id.read(), "default");
        let summaries = mgr_safe.list_summaries();
        assert!(
            summaries.iter().any(|s| s.id == "healthy_keep"),
            "Healthy world must stay available alongside corrupted ones"
        );
        assert!(
            !summaries.iter().any(|s| s.id == "corrupted_bin"),
            "Unrecoverable corrupted world must be skipped cleanly"
        );

        let _ = fs::remove_dir_all(&tmp);
    }
}
