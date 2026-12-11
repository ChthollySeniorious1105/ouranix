use super::*;
use crate::server::WsEvent;
use parking_lot::RwLock;
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::sync::broadcast;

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
