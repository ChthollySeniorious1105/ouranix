use crate::world::World;
use std::collections::{BTreeSet, HashSet};
use std::time::{Duration, Instant};

mod chunk;
mod lod;
pub use chunk::{mesh_chunk_binary, mesh_chunks_parallel};
pub use lod::{mesh_lod_superchunk_binary, render_minimap_png};

/// Coalesced dirty batch `(dirty_columns_cx_cz, dirty_sections_cx_sy_cz)` drained from `DirtyChunkSet`.
pub type CoalescedDirtyBatch = (Vec<(i32, i32)>, Vec<(i32, i32, i32)>);

/// 16x16x16 incremental dirty chunk/section coalescer with configurable 30–50ms throttle window.
/// Deduplicates rapid voxel mutation bursts and automatically expands only adjacent boundary chunks/sections.
#[derive(Debug, Clone)]
pub struct DirtyChunkSet {
    /// Dirty 16x16x16 sub-chunks `(cx, sy, cz)`.
    pub sections: BTreeSet<(i32, i32, i32)>,
    /// Dirty 16x16 chunk columns `(cx, cz)` pushed to WebGL2 Studio.
    pub columns: BTreeSet<(i32, i32)>,
    /// Coalescing throttle window (default 40ms, clamped to 30..=50ms in Studio mode).
    pub coalesce_window: Duration,
    /// Timestamp when the first un-flushed dirty write entered this window.
    first_dirty_at: Option<Instant>,
}

impl DirtyChunkSet {
    pub fn new(window_ms: u64) -> Self {
        Self {
            sections: BTreeSet::new(),
            columns: BTreeSet::new(),
            coalesce_window: Duration::from_millis(window_ms.clamp(30, 50)),
            first_dirty_at: None,
        }
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.columns.is_empty() && self.sections.is_empty()
    }

    #[inline]
    pub fn len_columns(&self) -> usize {
        self.columns.len()
    }

    #[inline]
    pub fn len_sections(&self) -> usize {
        self.sections.len()
    }

    #[inline]
    fn note_dirty(&mut self, now: Instant) {
        if self.first_dirty_at.is_none() {
            self.first_dirty_at = Some(now);
        }
    }

    /// Mark a single mutated voxel `(x, y, z)` dirty along with any adjacent 16x16x16 neighbor section
    /// whose AO / face culling touches the mutated boundary (`lx|ly|lz == 0 || 15`).
    pub fn mark_voxel(&mut self, x: i32, y: i32, z: i32) {
        let cx = x.div_euclid(16);
        let sy = y.div_euclid(16);
        let cz = z.div_euclid(16);
        let lx = x.rem_euclid(16);
        let ly = y.rem_euclid(16);
        let lz = z.rem_euclid(16);
        self.note_dirty(Instant::now());

        self.sections.insert((cx, sy, cz));
        self.columns.insert((cx, cz));

        if lx == 0 {
            self.sections.insert((cx - 1, sy, cz));
            self.columns.insert((cx - 1, cz));
        } else if lx == 15 {
            self.sections.insert((cx + 1, sy, cz));
            self.columns.insert((cx + 1, cz));
        }
        if ly == 0 {
            self.sections.insert((cx, sy - 1, cz));
        } else if ly == 15 {
            self.sections.insert((cx, sy + 1, cz));
        }
        if lz == 0 {
            self.sections.insert((cx, sy, cz - 1));
            self.columns.insert((cx, cz - 1));
        } else if lz == 15 {
            self.sections.insert((cx, sy, cz + 1));
            self.columns.insert((cx, cz + 1));
        }
    }

    /// Merge a batch of already boundary-expanded dirty chunk columns `(cx, cz)` into the active window.
    pub fn insert_chunk_cols<I: IntoIterator<Item = (i32, i32)>>(&mut self, cols: I) {
        let now = Instant::now();
        let mut any = false;
        for ck in cols {
            self.columns.insert(ck);
            any = true;
        }
        if any {
            self.note_dirty(now);
        }
    }

    /// Mark a chunk column `(cx, cz)` and its 4 cardinal border neighbors dirty.
    pub fn mark_chunk_col_with_neighbors(&mut self, cx: i32, cz: i32) {
        self.insert_chunk_cols([
            (cx, cz),
            (cx - 1, cz),
            (cx + 1, cz),
            (cx, cz - 1),
            (cx, cz + 1),
        ]);
    }

    /// Returns `true` when dirty data is ready to flush (either the 30–50ms coalesce window elapsed,
    /// or accumulated dirty columns reached a large burst threshold).
    pub fn should_flush(&self, now: Instant) -> bool {
        if self.is_empty() {
            return false;
        }
        if self.columns.len() >= 128 {
            return true;
        }
        self.first_dirty_at
            .map(|t0| now.saturating_duration_since(t0) >= self.coalesce_window)
            .unwrap_or(false)
    }

    /// Drain all deduplicated dirty columns & 16x16x16 sections and reset the coalesce timer.
    pub fn drain_coalesced(&mut self) -> CoalescedDirtyBatch {
        self.first_dirty_at = None;
        let cols: Vec<(i32, i32)> = std::mem::take(&mut self.columns).into_iter().collect();
        let secs: Vec<(i32, i32, i32)> = std::mem::take(&mut self.sections).into_iter().collect();
        (cols, secs)
    }

    pub fn clear(&mut self) {
        self.columns.clear();
        self.sections.clear();
        self.first_dirty_at = None;
    }
}

/// Remesh only the coalesced dirty chunks from a `DirtyChunkSet` in parallel via Rayon.
pub fn mesh_dirty_set_parallel(
    world: &World,
    dirty: &mut DirtyChunkSet,
) -> Vec<((i32, i32), Vec<u8>)> {
    let (cols, _) = dirty.drain_coalesced();
    if cols.is_empty() {
        return Vec::new();
    }
    let bins = mesh_chunks_parallel(world, &cols);
    cols.into_iter().zip(bins).collect()
}

/// Collect unique `(cx, cz)` chunk columns touched by a slice of 16x16x16 sections.
pub fn sections_to_chunk_set(sections: &[(i32, i32, i32)]) -> HashSet<(i32, i32)> {
    sections.iter().map(|&(cx, _, cz)| (cx, cz)).collect()
}

#[cfg(test)]
mod fluid_tests;
#[cfg(test)]
mod tests_cull;
