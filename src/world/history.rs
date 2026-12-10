use super::*;

impl World {
    fn diff_chunk_voxels(cur: Option<&ChunkCol>, restored: Option<&ChunkCol>) -> usize {
        match (cur, restored) {
            (None, None) => 0,
            (Some(c), None) => c.non_air,
            (None, Some(r)) => r.non_air,
            (Some(c), Some(r)) => {
                let mut diff = 0usize;
                for (&sy, sc) in &c.sections {
                    match r.sections.get(&sy) {
                        Some(sr) => {
                            for i in 0..SECTION_LEN {
                                if sc.blocks[i] != sr.blocks[i] {
                                    diff += 1;
                                }
                            }
                        }
                        None => diff += sc.non_air as usize,
                    }
                }
                for (&sy, sr) in &r.sections {
                    if !c.sections.contains_key(&sy) {
                        diff += sr.non_air as usize;
                    }
                }
                diff
            }
        }
    }

    pub fn undo(&mut self) -> Option<(String, HashSet<(i32, i32)>)> {
        self.undo_with_count()
            .map(|(label, _reverted_voxels, dirty)| (label, dirty))
    }

    /// Pop the top transaction from `undo_stack`, restoring voxel/biome/entity state and
    /// returning `(label, reverted_voxels, expanded_dirty_chunks)`.
    pub fn undo_with_count(&mut self) -> Option<ScopedUndoResult> {
        let rec = self.undo_stack.pop()?;
        let mut dirty = HashSet::new();
        let mut reverted_voxels = 0usize;
        let label = match &rec {
            TxRecord::BlockDeltas {
                label,
                deltas,
                be_deltas,
                biome_deltas,
                de_snapshot,
                ve_snapshot,
            } => {
                for &(x, y, z, old, _) in deltas.iter().rev() {
                    if self.get_id(x, y, z) != old {
                        reverted_voxels += 1;
                    }
                    self.set_id_raw_no_tx(x, y, z, old);
                    dirty.insert((x.div_euclid(16), z.div_euclid(16)));
                }
                for &(ck, idx, old_b, _) in biome_deltas.iter().rev() {
                    if let Some(col) = self.chunks.get_mut(&ck)
                        && idx < 16
                    {
                        col.biomes[idx] = old_b;
                        dirty.insert(ck);
                    }
                }
                for (pos, old_be, _) in be_deltas.iter().rev() {
                    match old_be {
                        Some(d) => {
                            self.block_entities.insert(*pos, d.clone());
                        }
                        None => {
                            self.block_entities.remove(pos);
                        }
                    }
                }
                if let Some((before_de, _)) = de_snapshot {
                    self.display_entities = before_de.clone();
                }
                if let Some((before_ve, _)) = ve_snapshot {
                    self.vanilla_entities = before_ve.clone();
                }
                label.clone()
            }
            TxRecord::CompressedSnapshots {
                label,
                before_z,
                be_deltas,
                biome_deltas,
                de_snapshot,
                ve_snapshot,
                ..
            } => {
                let before = decompress_chunk_map(before_z);
                for (ck, col_opt) in before {
                    reverted_voxels +=
                        Self::diff_chunk_voxels(self.chunks.get(&ck), col_opt.as_ref());
                    match col_opt {
                        Some(col) => {
                            self.chunks.insert(ck, col);
                        }
                        None => {
                            self.chunks.remove(&ck);
                        }
                    }
                    dirty.insert(ck);
                }
                for &(ck, idx, old_b, _) in biome_deltas.iter().rev() {
                    if let Some(col) = self.chunks.get_mut(&ck)
                        && idx < 16
                    {
                        col.biomes[idx] = old_b;
                        dirty.insert(ck);
                    }
                }
                for (pos, old_be, _) in be_deltas.iter().rev() {
                    match old_be {
                        Some(d) => {
                            self.block_entities.insert(*pos, d.clone());
                        }
                        None => {
                            self.block_entities.remove(pos);
                        }
                    }
                }
                if let Some((before_de, _)) = de_snapshot {
                    self.display_entities = before_de.clone();
                }
                if let Some((before_ve, _)) = ve_snapshot {
                    self.vanilla_entities = before_ve.clone();
                }
                label.clone()
            }
        };
        self.redo_stack.push(rec);
        self.revision = self.revision.wrapping_add(1);
        self.last_diff_summary = None;
        self.last_diff_rev = 0;
        Some((label, reverted_voxels, self.expand_dirty(dirty)))
    }

    /// Scoped partial undo by operation label (`exact` match first, then case-insensitive substring).
    /// If the matching transaction is on top of `undo_stack`, pops it cleanly; if buried under newer
    /// edits, reverts only its voxels/block-entities inside a new atomic `"partial_undo:<label>"` tx
    /// so unrelated newer edits remain untouched and the partial undo itself is redoable/undoable!
    pub fn undo_by_label(&mut self, target_label: &str) -> Option<ScopedUndoResult> {
        let needle = target_label.trim();
        if needle.is_empty() || self.undo_stack.is_empty() {
            return None;
        }
        let needle_lc = needle.to_lowercase();
        let idx = self
            .undo_stack
            .iter()
            .rposition(|r| r.label().eq_ignore_ascii_case(needle))
            .or_else(|| {
                self.undo_stack
                    .iter()
                    .rposition(|r| r.label().to_lowercase().contains(&needle_lc))
            })?;

        if idx + 1 == self.undo_stack.len() {
            return self.undo_with_count();
        }

        let rec = self.undo_stack[idx].clone();
        let matched_label = rec.label().to_string();
        let mut reverted = 0usize;
        self.begin_tx(&format!("partial_undo:{}", matched_label), false);
        match &rec {
            TxRecord::BlockDeltas {
                deltas, be_deltas, ..
            } => {
                for &(x, y, z, old, new_v) in deltas.iter().rev() {
                    if self.get_id(x, y, z) == new_v {
                        self.set_id(x, y, z, old);
                        reverted += 1;
                    }
                }
                for (pos, old_be, _) in be_deltas.iter().rev() {
                    match old_be {
                        Some(d) => self.set_block_entity(pos.0, pos.1, pos.2, d.clone()),
                        None => self.remove_block_entity(pos.0, pos.1, pos.2),
                    }
                }
            }
            TxRecord::CompressedSnapshots {
                before_z,
                after_z,
                be_deltas,
                ..
            } => {
                let before = decompress_chunk_map(before_z);
                let after = decompress_chunk_map(after_z);
                for (&(cx, cz), after_opt) in &after {
                    let before_opt = before.get(&(cx, cz)).and_then(|o| o.as_ref());
                    let mut sy_set: HashSet<i32> = HashSet::new();
                    if let Some(col) = after_opt {
                        sy_set.extend(col.sections.keys().copied());
                    }
                    if let Some(col) = before_opt {
                        sy_set.extend(col.sections.keys().copied());
                    }
                    for sy in sy_set {
                        for ly in 0..16 {
                            let wy = sy * 16 + ly;
                            for lz in 0..16 {
                                let wz = cz * 16 + lz as i32;
                                for lx in 0..16 {
                                    let wx = cx * 16 + lx as i32;
                                    let b_id = before_opt.map(|c| c.get(lx, wy, lz)).unwrap_or(0);
                                    let a_id =
                                        after_opt.as_ref().map(|c| c.get(lx, wy, lz)).unwrap_or(0);
                                    if b_id != a_id && self.get_id(wx, wy, wz) == a_id {
                                        self.set_id(wx, wy, wz, b_id);
                                        reverted += 1;
                                    }
                                }
                            }
                        }
                    }
                }
                for (pos, old_be, _) in be_deltas.iter().rev() {
                    match old_be {
                        Some(d) => self.set_block_entity(pos.0, pos.1, pos.2, d.clone()),
                        None => self.remove_block_entity(pos.0, pos.1, pos.2),
                    }
                }
            }
        }
        let dirty = self.commit_tx();
        Some((matched_label, reverted, dirty))
    }

    /// Scoped partial undo strictly inside an axis-aligned `bbox = [x0, y0, z0, x1, y1, z1]`
    /// (with optional `label_filter` and up to `max_steps` matching transactions reverted).
    /// Leaves all voxels outside `bbox` completely untouched!
    pub fn undo_in_bbox(
        &mut self,
        raw_bbox: [i32; 6],
        label_filter: Option<&str>,
        max_steps: usize,
    ) -> Option<ScopedUndoResult> {
        let bx0 = raw_bbox[0].min(raw_bbox[3]);
        let by0 = raw_bbox[1].min(raw_bbox[4]);
        let bz0 = raw_bbox[2].min(raw_bbox[5]);
        let bx1 = raw_bbox[0].max(raw_bbox[3]);
        let by1 = raw_bbox[1].max(raw_bbox[4]);
        let bz1 = raw_bbox[2].max(raw_bbox[5]);
        let steps_cap = max_steps.clamp(1, 16);
        let filter_lc = label_filter
            .map(|s| s.trim().to_lowercase())
            .filter(|s| !s.is_empty());

        let cx0 = bx0.div_euclid(16);
        let cx1 = bx1.div_euclid(16);
        let cz0 = bz0.div_euclid(16);
        let cz1 = bz1.div_euclid(16);

        // Collect matching voxel restores across up to `steps_cap` recent transactions touching `bbox`
        let mut restores: Vec<(i32, i32, i32, u16)> = Vec::new();
        let mut be_restores: Vec<((i32, i32, i32), Option<BlockEntityData>)> = Vec::new();
        let mut matched_labels: Vec<String> = Vec::new();
        let mut seen_pos: HashSet<(i32, i32, i32)> = HashSet::new();

        for rec in self.undo_stack.iter().rev() {
            if matched_labels.len() >= steps_cap {
                break;
            }
            if let Some(ref flt) = filter_lc
                && !rec.label().to_lowercase().contains(flt)
            {
                continue;
            }
            let mut hit_in_rec = false;
            match rec {
                TxRecord::BlockDeltas {
                    label,
                    deltas,
                    be_deltas,
                    ..
                } => {
                    for &(x, y, z, old, _new_v) in deltas.iter().rev() {
                        if x >= bx0 && x <= bx1 && y >= by0 && y <= by1 && z >= bz0 && z <= bz1 {
                            if seen_pos.insert((x, y, z)) {
                                restores.push((x, y, z, old));
                            } else if let Some(prev) = restores
                                .iter_mut()
                                .find(|r| r.0 == x && r.1 == y && r.2 == z)
                            {
                                // Earlier transaction overrides target state for multi-step bbox revert
                                prev.3 = old;
                            }
                            hit_in_rec = true;
                        }
                    }
                    for (pos, old_be, _) in be_deltas.iter().rev() {
                        if pos.0 >= bx0
                            && pos.0 <= bx1
                            && pos.1 >= by0
                            && pos.1 <= by1
                            && pos.2 >= bz0
                            && pos.2 <= bz1
                        {
                            be_restores.push((*pos, old_be.clone()));
                            hit_in_rec = true;
                        }
                    }
                    if hit_in_rec {
                        matched_labels.push(label.clone());
                    }
                }
                TxRecord::CompressedSnapshots {
                    label,
                    before_z,
                    after_z,
                    be_deltas,
                    ..
                } => {
                    let before = decompress_chunk_map(before_z);
                    let after = decompress_chunk_map(after_z);
                    for cx in cx0..=cx1 {
                        for cz in cz0..=cz1 {
                            if !before.contains_key(&(cx, cz)) && !after.contains_key(&(cx, cz)) {
                                continue;
                            }
                            let b_col = before.get(&(cx, cz)).and_then(|o| o.as_ref());
                            let a_col = after.get(&(cx, cz)).and_then(|o| o.as_ref());
                            let lx_lo = (bx0 - cx * 16).clamp(0, 15) as usize;
                            let lx_hi = (bx1 - cx * 16).clamp(0, 15) as usize;
                            let lz_lo = (bz0 - cz * 16).clamp(0, 15) as usize;
                            let lz_hi = (bz1 - cz * 16).clamp(0, 15) as usize;
                            let sy0 = by0.div_euclid(16);
                            let sy1 = by1.div_euclid(16);
                            for sy in sy0..=sy1 {
                                let b_sec = b_col.and_then(|c| c.sections.get(&sy));
                                let a_sec = a_col.and_then(|c| c.sections.get(&sy));
                                if b_sec.is_none() && a_sec.is_none() {
                                    continue;
                                }
                                let ly_lo = (by0 - sy * 16).clamp(0, 15) as usize;
                                let ly_hi = (by1 - sy * 16).clamp(0, 15) as usize;
                                for ly in ly_lo..=ly_hi {
                                    let wy = sy * 16 + ly as i32;
                                    for lz in lz_lo..=lz_hi {
                                        let wz = cz * 16 + lz as i32;
                                        for lx in lx_lo..=lx_hi {
                                            let wx = cx * 16 + lx as i32;
                                            let b_id =
                                                b_sec.map(|s| s.get(lx, ly, lz)).unwrap_or(0);
                                            let a_id =
                                                a_sec.map(|s| s.get(lx, ly, lz)).unwrap_or(0);
                                            if b_id != a_id {
                                                if seen_pos.insert((wx, wy, wz)) {
                                                    restores.push((wx, wy, wz, b_id));
                                                } else if let Some(prev) = restores
                                                    .iter_mut()
                                                    .find(|r| r.0 == wx && r.1 == wy && r.2 == wz)
                                                {
                                                    prev.3 = b_id;
                                                }
                                                hit_in_rec = true;
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    for (pos, old_be, _) in be_deltas.iter().rev() {
                        if pos.0 >= bx0
                            && pos.0 <= bx1
                            && pos.1 >= by0
                            && pos.1 <= by1
                            && pos.2 >= bz0
                            && pos.2 <= bz1
                        {
                            be_restores.push((*pos, old_be.clone()));
                            hit_in_rec = true;
                        }
                    }
                    if hit_in_rec {
                        matched_labels.push(label.clone());
                    }
                }
            }
        }

        if matched_labels.is_empty() {
            return None;
        }
        let summary_label = matched_labels.join(",");
        self.begin_tx(
            &format!("partial_undo_bbox:{}", summary_label),
            restores.len() > 80_000,
        );
        let mut reverted = 0usize;
        for (x, y, z, old) in restores {
            if self.get_id(x, y, z) != old {
                self.set_id(x, y, z, old);
                reverted += 1;
            }
        }
        for (pos, old_be) in be_restores {
            match old_be {
                Some(d) => self.set_block_entity(pos.0, pos.1, pos.2, d),
                None => self.remove_block_entity(pos.0, pos.1, pos.2),
            }
        }
        let dirty = self.commit_tx();
        Some((summary_label, reverted, dirty))
    }

    pub fn redo(&mut self) -> Option<(String, HashSet<(i32, i32)>)> {
        let rec = self.redo_stack.pop()?;
        let mut dirty = HashSet::new();
        let label = match &rec {
            TxRecord::BlockDeltas {
                label,
                deltas,
                be_deltas,
                biome_deltas,
                de_snapshot,
                ve_snapshot,
            } => {
                for &(x, y, z, _, new_v) in deltas.iter() {
                    self.set_id_raw_no_tx(x, y, z, new_v);
                    dirty.insert((x.div_euclid(16), z.div_euclid(16)));
                }
                for &(ck, idx, _, new_b) in biome_deltas.iter() {
                    if let Some(col) = self.chunks.get_mut(&ck)
                        && idx < 16
                    {
                        col.biomes[idx] = new_b;
                        dirty.insert(ck);
                    }
                }
                for (pos, _, new_be) in be_deltas.iter() {
                    match new_be {
                        Some(d) => {
                            self.block_entities.insert(*pos, d.clone());
                        }
                        None => {
                            self.block_entities.remove(pos);
                        }
                    }
                }
                if let Some((_, after_de)) = de_snapshot {
                    self.display_entities = after_de.clone();
                }
                if let Some((_, after_ve)) = ve_snapshot {
                    self.vanilla_entities = after_ve.clone();
                }
                label.clone()
            }
            TxRecord::CompressedSnapshots {
                label,
                after_z,
                be_deltas,
                biome_deltas,
                de_snapshot,
                ve_snapshot,
                ..
            } => {
                let after = decompress_chunk_map(after_z);
                for (ck, col_opt) in after {
                    match col_opt {
                        Some(col) => {
                            self.chunks.insert(ck, col);
                        }
                        None => {
                            self.chunks.remove(&ck);
                        }
                    }
                    dirty.insert(ck);
                }
                for &(ck, idx, _, new_b) in biome_deltas.iter() {
                    if let Some(col) = self.chunks.get_mut(&ck)
                        && idx < 16
                    {
                        col.biomes[idx] = new_b;
                        dirty.insert(ck);
                    }
                }
                for (pos, _, new_be) in be_deltas.iter() {
                    match new_be {
                        Some(d) => {
                            self.block_entities.insert(*pos, d.clone());
                        }
                        None => {
                            self.block_entities.remove(pos);
                        }
                    }
                }
                if let Some((_, after_de)) = de_snapshot {
                    self.display_entities = after_de.clone();
                }
                if let Some((_, after_ve)) = ve_snapshot {
                    self.vanilla_entities = after_ve.clone();
                }
                label.clone()
            }
        };
        self.undo_stack.push(rec);
        self.revision = self.revision.wrapping_add(1);
        self.last_diff_summary = None;
        self.last_diff_rev = 0;
        Some((label, self.expand_dirty(dirty)))
    }

    fn extract_part_tag_from_label(label: &str) -> Option<String> {
        let start = label.find("[part:")?;
        let rest = &label[start + 6..];
        let end = rest.find(']')?;
        let pid = rest[..end].trim();
        if pid.is_empty() {
            None
        } else {
            Some(pid.to_string())
        }
    }

    fn tag_last_tx_with_part(&mut self, part_id: &str) {
        let suffix = format!(" [part:{part_id}]");
        if let Some(last) = self.undo_stack.last_mut() {
            match last {
                TxRecord::BlockDeltas { label, .. }
                | TxRecord::CompressedSnapshots { label, .. } => {
                    if !label.contains(&suffix) {
                        label.push_str(&suffix);
                    }
                }
            }
        }
    }

    /// Record or update a first-class named structural part from the most recently committed transaction.
    /// Captures exact pre-edit restore deltas so `reset_named_part(part_id)` can cleanly undo ONLY
    /// this part later without disturbing unrelated edits!
    pub fn record_part_from_last_tx(
        &mut self,
        part_id: &str,
        op: &str,
        kind: &str,
    ) -> Option<WorldPartRecord> {
        let pid = part_id.trim();
        if pid.is_empty() {
            return None;
        }
        let bounds = self.last_tx_bounds?;
        let mut restore_deltas: Vec<([i32; 3], String)> =
            Vec::with_capacity(self.last_tx_restore_deltas.len());
        for &([x, y, z], old_id) in &self.last_tx_restore_deltas {
            let spec = if old_id == 0 {
                "minecraft:air".to_string()
            } else {
                self.palette.vis(old_id).full_spec.clone()
            };
            restore_deltas.push(([x, y, z], spec));
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let active_refspec_hash = self
            .refspec
            .as_ref()
            .map(|r| r.refspec_sha256.clone())
            .filter(|s| !s.is_empty());
        let rec = WorldPartRecord {
            part_id: pid.to_string(),
            op: op.to_string(),
            kind: kind.to_string(),
            bounds,
            voxel_count: self.last_tx_blocks.max(restore_deltas.len()),
            revision: self.revision,
            updated_at: now,
            restore_deltas,
            refspec_sha256: active_refspec_hash,
        };
        self.parts.insert(pid.to_string(), rec.clone());
        self.tag_last_tx_with_part(pid);
        Some(rec)
    }

    /// Targeted local repair/reset of a single named `part_id`: restores exact pre-part blocks
    /// (or clears strictly within the part's bounding box if loaded from a compact snapshot)
    /// inside a new undoable transaction, leaving all other regions untouched.
    pub fn reset_named_part(&mut self, part_id: &str) -> Result<PartResetOutcome, String> {
        let pid = part_id.trim();
        let Some(rec) = self.parts.remove(pid) else {
            return Err(format!(
                "Named part `{pid}` not found. Available parts: {:?}",
                self.parts.keys().collect::<Vec<_>>()
            ));
        };
        self.begin_tx(&format!("reset_part [part:{pid}]"), false);
        let mut reverted = 0usize;
        if !rec.restore_deltas.is_empty() {
            for ([x, y, z], old_spec) in &rec.restore_deltas {
                let target_id = if old_spec == "minecraft:air" || old_spec == "air" {
                    0u16
                } else {
                    self.palette.get_or_insert(old_spec)
                };
                if self.get_id(*x, *y, *z) != target_id {
                    self.set_id(*x, *y, *z, target_id);
                    reverted += 1;
                }
            }
        } else {
            let [x0, y0, z0, x1, y1, z1] = rec.bounds;
            for y in y0.min(y1)..=y0.max(y1) {
                for z in z0.min(z1)..=z0.max(z1) {
                    for x in x0.min(x1)..=x0.max(x1) {
                        if self.get_id(x, y, z) != 0 {
                            self.set_id(x, y, z, 0);
                            reverted += 1;
                        }
                    }
                }
            }
        }
        let dirty = self.commit_tx();
        Ok((rec, reverted, dirty))
    }

    /// Return the full incremental history timeline (applied `undo` entries followed by `redo` entries).
    pub fn history_timeline(&self) -> Vec<HistoryNodeInfo> {
        let cur_depth = self.undo_stack.len();
        let mut nodes = Vec::with_capacity(self.undo_stack.len() + self.redo_stack.len());
        let summarize = |rec: &TxRecord, depth: usize, stack: &'static str| -> HistoryNodeInfo {
            let (label, changed) = match rec {
                TxRecord::BlockDeltas { label, deltas, .. } => (label.clone(), deltas.len()),
                TxRecord::CompressedSnapshots { label, after_z, .. } => {
                    (label.clone(), after_z.len().max(1))
                }
            };
            let part_id = Self::extract_part_tag_from_label(&label);
            HistoryNodeInfo {
                depth,
                stack,
                is_current: stack == "undo" && depth == cur_depth,
                label,
                part_id,
                changed_voxels: changed,
            }
        };
        for (i, rec) in self.undo_stack.iter().enumerate() {
            nodes.push(summarize(rec, i + 1, "undo"));
        }
        for (i, rec) in self.redo_stack.iter().rev().enumerate() {
            nodes.push(summarize(rec, cur_depth + i + 1, "redo"));
        }
        nodes
    }

    /// Jump cleanly forward or backward in incremental history to `target_depth`
    /// (`0` = undo everything currently in `undo_stack`; `undo_stack.len() + redo_stack.len()` = newest).
    pub fn rollback_to_undo_depth(
        &mut self,
        target_depth: usize,
    ) -> Result<(usize, HashSet<(i32, i32)>), String> {
        let max_depth = self.undo_stack.len() + self.redo_stack.len();
        if target_depth > max_depth {
            return Err(format!(
                "Requested history depth {} exceeds available history ({} total steps)",
                target_depth, max_depth
            ));
        }
        let mut all_dirty = HashSet::new();
        let mut steps_applied = 0usize;
        while self.undo_stack.len() > target_depth {
            let Some((_, dirty)) = self.undo() else {
                break;
            };
            all_dirty.extend(dirty);
            steps_applied += 1;
        }
        while self.undo_stack.len() < target_depth {
            let Some((_, dirty)) = self.redo() else {
                break;
            };
            all_dirty.extend(dirty);
            steps_applied += 1;
        }
        Ok((steps_applied, all_dirty))
    }

    pub(super) fn set_id_raw_no_tx(&mut self, x: i32, y: i32, z: i32, val: u16) {
        let cx = x.div_euclid(16);
        let cz = z.div_euclid(16);
        let lx = x.rem_euclid(16) as usize;
        let lz = z.rem_euclid(16) as usize;
        if val == 0 {
            if let Some(col) = self.chunks.get_mut(&(cx, cz)) {
                col.set(lx, y, lz, 0);
                if col.non_air == 0 {
                    self.chunks.remove(&(cx, cz));
                }
            }
        } else {
            self.chunks.entry((cx, cz)).or_default().set(lx, y, lz, val);
        }
    }

    pub(super) fn expand_dirty(&self, dirty: HashSet<(i32, i32)>) -> HashSet<(i32, i32)> {
        let mut out = HashSet::with_capacity(dirty.len() * 2);
        for (cx, cz) in dirty {
            out.insert((cx, cz));
            for (nx, nz) in [(cx - 1, cz), (cx + 1, cz), (cx, cz - 1), (cx, cz + 1)] {
                if self.chunks.contains_key(&(nx, nz)) {
                    out.insert((nx, nz));
                }
            }
        }
        out
    }

    /// Switch this world's target Minecraft version (`1.20.1` | `1.21.1` | `1.21.11`, default `1.21.11`),
    /// optionally converting all existing incompatible vanilla blocks & biomes to the closest authentic substitutes!
    pub fn set_mc_version(
        &mut self,
        ver: crate::mc_version::McVersion,
        convert_existing: bool,
    ) -> (usize, BTreeMap<String, String>, HashSet<(i32, i32)>) {
        self.mc_version = ver;
        self.palette.target_version = ver;
        let mut substitutions: BTreeMap<String, String> = BTreeMap::new();
        let mut converted_blocks = 0usize;
        let mut dirty: HashSet<(i32, i32)> = HashSet::new();

        if !convert_existing {
            self.revision = self.revision.wrapping_add(1);
            return (0, substitutions, dirty);
        }

        // Adapt biome palette entries (e.g. pale_garden -> dark_forest for 1.20.1 / 1.21.1)
        for b in &mut self.biome_palette {
            let adapted = ver.adapt_biome(b).to_string();
            if adapted != *b {
                *b = adapted;
            }
        }
        self.biome_to_id.clear();
        for (i, b) in self.biome_palette.iter().enumerate() {
            self.biome_to_id.entry(b.clone()).or_insert(i as u8);
        }

        // Build palette ID remap for any vanilla blocks that do not exist in `ver`!
        let old_len = self.palette.id_to_vis.len();
        let mut id_remap: HashMap<u16, u16> = HashMap::new();
        let old_specs: Vec<(u16, String)> = (1..old_len)
            .map(|i| (i as u16, self.palette.id_to_vis[i].full_spec.clone()))
            .collect();
        for (old_id, old_spec) in old_specs {
            let (new_spec, _) = self.palette.normalize_spec_for(&old_spec, ver);
            if new_spec != old_spec {
                let new_id = self.palette.get_or_insert(&new_spec);
                id_remap.insert(old_id, new_id);
                let old_base = old_spec.split('[').next().unwrap_or(&old_spec).to_string();
                let new_base = new_spec.split('[').next().unwrap_or(&new_spec).to_string();
                substitutions.entry(old_base).or_insert(new_base);
            }
        }

        if !id_remap.is_empty() {
            for (&(cx, cz), col) in &mut self.chunks {
                let mut col_changed = false;
                for sec in col.sections.values_mut() {
                    if sec.non_air == 0 {
                        continue;
                    }
                    for slot in sec.blocks.iter_mut() {
                        if let Some(&nid) = id_remap.get(slot) {
                            *slot = nid;
                            converted_blocks += 1;
                            col_changed = true;
                        }
                    }
                }
                if col_changed {
                    dirty.insert((cx, cz));
                }
            }
        }

        // Also adapt any `block_display` display entities to the new target MC version!
        for de in &mut self.display_entities {
            if de.kind == "block_display" && !de.block_spec.is_empty() {
                let (ns, _) = self.palette.normalize_spec_for(&de.block_spec, ver);
                if ns != de.block_spec {
                    let old_b = de
                        .block_spec
                        .split('[')
                        .next()
                        .unwrap_or(&de.block_spec)
                        .to_string();
                    let new_b = ns.split('[').next().unwrap_or(&ns).to_string();
                    substitutions.entry(old_b).or_insert(new_b);
                    let _ = self.palette.get_or_insert(&ns);
                    de.block_spec = ns;
                }
            }
        }

        self.revision = self.revision.wrapping_add(1);
        (converted_blocks, substitutions, dirty)
    }

    pub fn info(&self) -> WorldInfo {
        let mut non_air = 0usize;
        let mut used_states = vec![false; self.palette.id_to_vis.len()];
        let mut used_biomes = [false; 256];

        for col in self.chunks.values() {
            if col.non_air == 0 {
                continue;
            }
            non_air += col.non_air;
            for &b in &col.biomes {
                used_biomes[b as usize] = true;
            }
            for sec in col.sections.values() {
                if sec.non_air == 0 {
                    continue;
                }
                for &id in sec.blocks.iter() {
                    if id != 0 {
                        let idx = id as usize;
                        if idx < used_states.len() {
                            used_states[idx] = true;
                        }
                    }
                }
            }
        }

        let unique_states = used_states.into_iter().filter(|&used| used).count();
        let unique_biomes = used_biomes.into_iter().filter(|&used| used).count();
        let bounds = self
            .occupied_bounds()
            .map(|[min_x, min_y, min_z, max_x, max_y, max_z]| WorldBounds {
                min_x,
                max_x,
                min_y,
                max_y,
                min_z,
                max_z,
            });

        let undo_bytes: usize = self.undo_stack.iter().map(|r| r.byte_size()).sum::<usize>()
            + self.redo_stack.iter().map(|r| r.byte_size()).sum::<usize>();

        WorldInfo {
            name: self.name.clone(),
            mc_version: self.mc_version.as_str().to_string(),
            mod_loader: self.mod_loader.clone(),
            min_y_limit: self.min_y_limit,
            max_y_limit: self.max_y_limit,
            chunk_count: self.chunks.len(),
            non_air_blocks: non_air,
            unique_states,
            unique_biomes,
            bounds,
            spawn: self.spawn,
            undo_depth: self.undo_stack.len(),
            redo_depth: self.redo_stack.len(),
            undo_ram_mb: ((undo_bytes as f64 / (1024.0 * 1024.0)) * 100.0).round() / 100.0,
            custom_block_entities: self.block_entities.len(),
            display_entities_count: self.display_entities.len(),
            vanilla_entities_count: self.vanilla_entities.len(),
            annotations_count: self.annotations.iter().filter(|a| !a.resolved).count(),
            parts_count: self.parts.len(),
            region_locks: self.region_locks.values().cloned().collect(),
        }
    }

    /// Exact pixel-tight occupied bounding box `[min_x, min_y, min_z, max_x, max_y, max_z]`
    /// computed in sub-millisecond time by scanning only outer boundary chunks & sections!
    pub fn occupied_bounds(&self) -> Option<[i32; 6]> {
        let mut min_cx = i32::MAX;
        let mut max_cx = i32::MIN;
        let mut min_cz = i32::MAX;
        let mut max_cz = i32::MIN;
        let mut min_sy = i32::MAX;
        let mut max_sy = i32::MIN;

        for (&(cx, cz), col) in &self.chunks {
            if col.non_air == 0 {
                continue;
            }
            let mut has_any = false;
            for (&sy, sec) in &col.sections {
                if sec.non_air > 0 {
                    has_any = true;
                    min_sy = min_sy.min(sy);
                    max_sy = max_sy.max(sy);
                }
            }
            if has_any {
                min_cx = min_cx.min(cx);
                max_cx = max_cx.max(cx);
                min_cz = min_cz.min(cz);
                max_cz = max_cz.max(cz);
            }
        }
        if min_cx > max_cx || min_sy > max_sy {
            return None;
        }

        let mut min_x = i32::MAX;
        let mut max_x = i32::MIN;
        let mut min_y = i32::MAX;
        let mut max_y = i32::MIN;
        let mut min_z = i32::MAX;
        let mut max_z = i32::MIN;

        for (&(cx, cz), col) in &self.chunks {
            if col.non_air == 0 {
                continue;
            }
            let on_xz_edge = cx == min_cx || cx == max_cx || cz == min_cz || cz == max_cz;
            let bx0 = cx * 16;
            let bz0 = cz * 16;
            for (&sy, sec) in &col.sections {
                if sec.non_air == 0 {
                    continue;
                }
                let on_y_edge = sy == min_sy || sy == max_sy;
                if !on_xz_edge && !on_y_edge {
                    continue;
                }
                let by0 = sy * 16;
                for ly in 0..16usize {
                    let wy = by0 + ly as i32;
                    for lz in 0..16usize {
                        let wz = bz0 + lz as i32;
                        for lx in 0..16usize {
                            if sec.get(lx, ly, lz) != 0 {
                                let wx = bx0 + lx as i32;
                                if wx < min_x {
                                    min_x = wx;
                                }
                                if wx > max_x {
                                    max_x = wx;
                                }
                                if wy < min_y {
                                    min_y = wy;
                                }
                                if wy > max_y {
                                    max_y = wy;
                                }
                                if wz < min_z {
                                    min_z = wz;
                                }
                                if wz > max_z {
                                    max_z = wz;
                                }
                            }
                        }
                    }
                }
            }
        }
        if min_x <= max_x {
            Some([min_x, min_y, min_z, max_x, max_y, max_z])
        } else {
            None
        }
    }

    /// Resolve effective export bounds when `exclude_pedestal == true`:
    /// raises `min_y` to strip solid subsurface terrain foundation slabs (e.g. the 16-layer stone
    /// pad created by `sculpt_terrain(profile="flat")`) while keeping the surface layer and all
    /// architectural voxels intact.
    pub fn export_bounds_without_pedestal(&self, explicit: Option<[i32; 6]>) -> Option<[i32; 6]> {
        let mut b = explicit.or_else(|| self.occupied_bounds())?;
        if let Some([_, ay0, _, _, _, _]) = self.arch_edit_bounds {
            let cut_y = (ay0 - 1).clamp(b[1], b[4]);
            b[1] = b[1].max(cut_y);
            return Some(b);
        }
        let mut cut_y = b[1];
        for y in b[1]..b[4] {
            let mut total = 0usize;
            let mut sub_soil = 0usize;
            for (&(cx, cz), col) in &self.chunks {
                if col.non_air == 0 {
                    continue;
                }
                let bx0 = cx * 16;
                let bz0 = cz * 16;
                if bx0 + 15 < b[0] || bx0 > b[3] || bz0 + 15 < b[2] || bz0 > b[5] {
                    continue;
                }
                for lz in 0..16usize {
                    let wz = bz0 + lz as i32;
                    if wz < b[2] || wz > b[5] {
                        continue;
                    }
                    for lx in 0..16usize {
                        let wx = bx0 + lx as i32;
                        if wx < b[0] || wx > b[3] {
                            continue;
                        }
                        let id = col.get(lx, y, lz);
                        if id != 0 {
                            total += 1;
                            let base = self.palette.vis(id).base_name.as_str();
                            if matches!(
                                base,
                                "stone" | "deepslate" | "bedrock" | "dirt" | "andesite" | "tuff"
                            ) {
                                sub_soil += 1;
                            }
                        }
                    }
                }
            }
            if total > 0 && sub_soil * 100 >= total * 90 {
                cut_y = y + 1;
            } else {
                break;
            }
        }
        b[1] = b[1].max(cut_y.min(b[4]));
        Some(b)
    }
}
