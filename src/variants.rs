//! Region design-variant snapshots (A/B/C branches) and Display Entity transform/command helpers.
//!
//! - **Is / Is not**: Captures bounded voxel + block-entity + display-entity snapshots for non-destructive
//!   region switching, and generates versioned `.mcfunction` summon commands; not a world-level persistence
//!   format (see `src/projects.rs`).
//! - **Must / Must not**: Switching or committing variants MUST execute atomically inside `World`'s `TxRecord`
//!   so Undo/Redo remains consistent; `.mcfunction` output MUST sanitize newlines, control chars, and SNBT
//!   strings to prevent command injection.
//! - **Boundaries & caveats**: Variant snapshots live in memory per world and scale with the selected bbox
//!   volume; Display Entities and Armor Stand commands follow target `McVersion` (`1.20.1`–`26.3`) NBT rules.

use crate::mc_version::McVersion;
use crate::sculpt_tools::mark_dirty_with_neighbors;
use crate::world::{BlockEntityData, DisplayEntity, World, euler_to_quat_mc};
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::io::Cursor;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

// ============================================================================
// PART 1: REGION DESIGN VARIANTS (BRANCH SNAPSHOTS & ENGINE PARAMETRIC DRAFTER)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct VariantAuditSnapshot {
    #[serde(default)]
    pub verdict: String,
    #[serde(default)]
    pub craft_score: i64,
    #[serde(default)]
    pub craft_grade: String,
    #[serde(default)]
    pub blocking_count: usize,
    #[serde(default)]
    pub blocking_codes: Vec<String>,
    #[serde(default)]
    pub block_count: usize,
    #[serde(default)]
    pub unique_states: usize,
    #[serde(default)]
    pub height_span: i32,
    #[serde(default)]
    pub non_cube_pct: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DesignVariant {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub group: String,
    pub bounds: [i32; 6],
    /// Local palette table mapping `u16` index -> canonical blockstate spec (resilient across pack/mod reloads!)
    pub palette: Vec<String>,
    /// Compact non-air voxels relative to `(bounds[0], bounds[1], bounds[2])`: `(dx, dy, dz, palette_idx)`
    pub voxels: Vec<(i32, i32, i32, u16)>,
    #[serde(default)]
    pub block_entities: Vec<([i32; 3], BlockEntityData)>,
    #[serde(default)]
    pub display_entities: Vec<DisplayEntity>,
    /// Optional small base64 thumbnail dataURL (rendered server-side or captured by Studio viewport)
    #[serde(default)]
    pub thumbnail: String,
    /// Design axis explored (e.g. "roof_profile", "palette_shift", "eave_overhang", "manual")
    #[serde(default)]
    pub axis: String,
    /// Concrete parameter value along `axis` (e.g. "concave", "gabled", "warm_shift")
    #[serde(default)]
    pub axis_value: String,
    /// Concise trade-off / comparison summary derived from objective engine metrics
    #[serde(default)]
    pub note: String,
    /// Origin of this branch ("engine" | "human")
    #[serde(default)]
    pub source: String,
    /// World revision at the moment this branch was drafted/captured
    #[serde(default)]
    pub parent_rev: u64,
    /// Objective + internal audit snapshot recorded when this variant was drafted
    #[serde(default)]
    pub audit: Option<VariantAuditSnapshot>,
    pub created_at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VariantSummary {
    pub id: String,
    pub name: String,
    pub group: String,
    pub bounds: [i32; 6],
    pub block_count: usize,
    pub block_entity_count: usize,
    pub display_count: usize,
    pub unique_blocks: usize,
    pub thumbnail: String,
    #[serde(default)]
    pub axis: String,
    #[serde(default)]
    pub axis_value: String,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub parent_rev: u64,
    #[serde(default)]
    pub audit: Option<VariantAuditSnapshot>,
    pub active: bool,
    pub created_at: u64,
}

impl DesignVariant {
    pub fn summary(&self, active_id: Option<&str>) -> VariantSummary {
        VariantSummary {
            id: self.id.clone(),
            name: self.name.clone(),
            group: self.group.clone(),
            bounds: self.bounds,
            block_count: self.voxels.len(),
            block_entity_count: self.block_entities.len(),
            display_count: self.display_entities.len(),
            unique_blocks: self.palette.len(),
            thumbnail: self.thumbnail.clone(),
            axis: self.axis.clone(),
            axis_value: self.axis_value.clone(),
            note: self.note.clone(),
            source: self.source.clone(),
            parent_rev: self.parent_rev,
            audit: self.audit.clone(),
            active: active_id == Some(self.id.as_str()),
            created_at: self.created_at,
        }
    }

    /// Lightweight summary omitting base64 thumbnail payload (keeps MCP Agent receipts <= ~500 tokens!).
    pub fn compact_json(&self, active_id: Option<&str>) -> Value {
        json!({
            "id": self.id,
            "name": self.name,
            "group": self.group,
            "bounds": self.bounds,
            "axis": self.axis,
            "axis_value": self.axis_value,
            "note": self.note,
            "source": self.source,
            "parent_rev": self.parent_rev,
            "block_count": self.voxels.len(),
            "unique_blocks": self.palette.len(),
            "has_thumbnail": !self.thumbnail.is_empty(),
            "active": active_id == Some(self.id.as_str()),
            "audit": self.audit,
            "created_at": self.created_at,
        })
    }
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct SaveVariantReq {
    #[serde(default)]
    pub world_id: Option<String>,
    /// Optional existing ID to overwrite in place
    #[serde(default)]
    pub id: Option<String>,
    /// Human label (e.g. "方案 A · 蓝灰渐变顶", "方案 B · 赤陶金脊顶")
    #[serde(default)]
    pub name: String,
    /// Optional group name (e.g. "主屋顶", "全场景")
    #[serde(default)]
    pub group: String,
    /// Optional region `[x0, y0, z0, x1, y1, z1]` (defaults to full world occupied bounds!)
    #[serde(default)]
    pub bounds: Option<[i32; 6]>,
    /// Optional small preview thumbnail dataURL
    #[serde(default)]
    pub thumbnail: String,
    #[serde(default)]
    pub axis: String,
    #[serde(default)]
    pub axis_value: String,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub audit: Option<VariantAuditSnapshot>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ApplyVariantReq {
    #[serde(default)]
    pub world_id: Option<String>,
    pub id: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RenameVariantReq {
    #[serde(default)]
    pub world_id: Option<String>,
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CommitVariantReq {
    #[serde(default)]
    pub world_id: Option<String>,
    pub id: String,
    /// If true, remove sibling draft variants in the same group (or all others when group is empty)
    #[serde(default)]
    pub prune_others: bool,
}

#[inline]
fn de_inside_bounds(de: &DisplayEntity, b: [i32; 6]) -> bool {
    let x = de.pos[0];
    let y = de.pos[1];
    let z = de.pos[2];
    x >= b[0] as f64 - 0.5
        && x <= b[3] as f64 + 1.5
        && y >= b[1] as f64 - 0.5
        && y <= b[4] as f64 + 1.5
        && z >= b[2] as f64 - 0.5
        && z <= b[5] as f64 + 1.5
}

pub fn list_variants(w: &World) -> Vec<VariantSummary> {
    let act = w.active_variant_id.as_deref();
    w.variants.iter().map(|v| v.summary(act)).collect()
}

/// Capture a lightweight non-air delta snapshot of `[x0..=x1, y0..=y1, z0..=z1]` (or full occupied bounds).
pub fn save_variant(w: &mut World, req: &SaveVariantReq) -> Result<VariantSummary, String> {
    const MAX_VARIANTS: usize = 24;
    let raw_b = if let Some(b) = req.bounds {
        [
            b[0].min(b[3]),
            b[1].min(b[4]),
            b[2].min(b[5]),
            b[0].max(b[3]),
            b[1].max(b[4]),
            b[2].max(b[5]),
        ]
    } else {
        w.occupied_bounds()
            .ok_or_else(|| "当前场景为空，无法保存设计方案分支！请先建造或框选区域。".to_string())?
    };

    let [x0, y0, z0, x1, y1, z1] = raw_b;
    let vol =
        (x1 - x0 + 1).max(1) as i64 * (y1 - y0 + 1).max(1) as i64 * (z1 - z0 + 1).max(1) as i64;
    if vol > 8_000_000 {
        return Err(format!(
            "选区体积过大 ({} 格，上限 8,000,000 格)，请先框选具体建筑或屋顶选区后再保存方案分支！",
            vol
        ));
    }

    let mut palette: Vec<String> = Vec::new();
    let mut spec_to_local: HashMap<u16, u16> = HashMap::new();
    let mut voxels: Vec<(i32, i32, i32, u16)> = Vec::new();

    let cx0 = x0.div_euclid(16);
    let cx1 = x1.div_euclid(16);
    let cz0 = z0.div_euclid(16);
    let cz1 = z1.div_euclid(16);
    let sy0 = y0.div_euclid(16);
    let sy1 = y1.div_euclid(16);

    for cx in cx0..=cx1 {
        for cz in cz0..=cz1 {
            let Some(col) = w.chunks.get(&(cx, cz)) else {
                continue;
            };
            let bx0 = cx * 16;
            let bz0 = cz * 16;
            for (&sy, sec) in col.sections.range(sy0..=sy1) {
                if sec.non_air == 0 {
                    continue;
                }
                let by0 = sy * 16;
                for ly in 0..16usize {
                    let wy = by0 + ly as i32;
                    if wy < y0 || wy > y1 {
                        continue;
                    }
                    for lz in 0..16usize {
                        let wz = bz0 + lz as i32;
                        if wz < z0 || wz > z1 {
                            continue;
                        }
                        for lx in 0..16usize {
                            let wx = bx0 + lx as i32;
                            if wx < x0 || wx > x1 {
                                continue;
                            }
                            let id = sec.get(lx, ly, lz);
                            if id == 0 {
                                continue;
                            }
                            let pidx = *spec_to_local.entry(id).or_insert_with(|| {
                                let idx = palette.len() as u16;
                                palette.push(w.palette.vis(id).full_spec.clone());
                                idx
                            });
                            voxels.push((wx - x0, wy - y0, wz - z0, pidx));
                        }
                    }
                }
            }
        }
    }

    let block_entities: Vec<([i32; 3], BlockEntityData)> = w
        .block_entities
        .iter()
        .filter(|&(&(bx, by, bz), _)| {
            bx >= x0 && bx <= x1 && by >= y0 && by <= y1 && bz >= z0 && bz <= z1
        })
        .map(|(&(bx, by, bz), be)| ([bx, by, bz], be.clone()))
        .collect();

    let display_entities: Vec<DisplayEntity> = w
        .display_entities
        .iter()
        .filter(|de| de_inside_bounds(de, raw_b))
        .cloned()
        .collect();

    let existing_idx = req
        .id
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .and_then(|id| w.variants.iter().position(|v| v.id == id));

    if existing_idx.is_none() && w.variants.len() >= MAX_VARIANTS {
        return Err(format!(
            "单个世界最多保留 {} 个设计方案分支，请先删除或敲定旧方案！",
            MAX_VARIANTS
        ));
    }

    let ts = now_unix();
    let label_char = (b'A' + (w.variants.len() as u8 % 26)) as char;
    let id = req
        .id
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|| format!("var-{}-{}", ts, w.variants.len() + 1));
    let name = if req.name.trim().is_empty() {
        format!("方案 {}", label_char)
    } else {
        req.name.trim().to_string()
    };
    let group = if req.group.trim().is_empty() {
        "默认选区".to_string()
    } else {
        req.group.trim().to_string()
    };
    // Cap thumbnail payload to ~96KB so world RAM stays feather-light
    let thumbnail = if req.thumbnail.len() <= 131_072 {
        req.thumbnail.clone()
    } else {
        String::new()
    };

    let source = if req.source.trim().is_empty() {
        "human".to_string()
    } else {
        req.source.trim().to_string()
    };

    let var = DesignVariant {
        id: id.clone(),
        name,
        group,
        bounds: raw_b,
        palette,
        voxels,
        block_entities,
        display_entities,
        thumbnail,
        axis: req.axis.trim().to_string(),
        axis_value: req.axis_value.trim().to_string(),
        note: req.note.trim().to_string(),
        source,
        parent_rev: w.revision,
        audit: req.audit.clone(),
        created_at: ts,
    };

    if let Some(i) = existing_idx {
        w.variants[i] = var;
    } else {
        w.variants.push(var);
    }
    w.active_variant_id = Some(id.clone());
    let summary = w
        .variants
        .iter()
        .find(|v| v.id == id)
        .ok_or_else(|| format!("保存后未找到设计方案分支 '{}'", id))?
        .summary(Some(&id));
    Ok(summary)
}

/// Losslessly switch the world's region to the saved Design Variant (atomic inside `TxRecord` Undo/Redo!).
pub fn apply_variant(
    w: &mut World,
    id: &str,
) -> Result<(VariantSummary, HashSet<(i32, i32)>), String> {
    let var = w
        .variants
        .iter()
        .find(|v| v.id == id)
        .cloned()
        .ok_or_else(|| format!("未找到设计方案分支 '{}'", id))?;

    let [x0, y0, z0, x1, y1, z1] = var.bounds;
    let mut dirty: HashSet<(i32, i32)> = HashSet::new();

    // Collect currently non-air coordinates inside bounds so we only touch occupied voxels when clearing!
    let mut to_clear: Vec<(i32, i32, i32)> = Vec::new();
    let cx0 = x0.div_euclid(16);
    let cx1 = x1.div_euclid(16);
    let cz0 = z0.div_euclid(16);
    let cz1 = z1.div_euclid(16);
    let sy0 = y0.div_euclid(16);
    let sy1 = y1.div_euclid(16);

    for cx in cx0..=cx1 {
        for cz in cz0..=cz1 {
            let Some(col) = w.chunks.get(&(cx, cz)) else {
                continue;
            };
            let bx0 = cx * 16;
            let bz0 = cz * 16;
            for (&sy, sec) in col.sections.range(sy0..=sy1) {
                if sec.non_air == 0 {
                    continue;
                }
                let by0 = sy * 16;
                for ly in 0..16usize {
                    let wy = by0 + ly as i32;
                    if wy < y0 || wy > y1 {
                        continue;
                    }
                    for lz in 0..16usize {
                        let wz = bz0 + lz as i32;
                        if wz < z0 || wz > z1 {
                            continue;
                        }
                        for lx in 0..16usize {
                            let wx = bx0 + lx as i32;
                            if wx < x0 || wx > x1 {
                                continue;
                            }
                            if sec.get(lx, ly, lz) != 0 {
                                to_clear.push((wx, wy, wz));
                            }
                        }
                    }
                }
            }
        }
    }

    // Pre-resolve local palette strings to live palette IDs
    let resolved_ids: Vec<u16> = var
        .palette
        .iter()
        .map(|spec| w.palette.get_or_insert(spec))
        .collect();

    let expect_massive = to_clear.len() + var.voxels.len() > 45_000;
    w.begin_tx(&format!("切换方案:{}", var.name), expect_massive);

    // 1) Clear existing voxels inside bounds
    for (wx, wy, wz) in to_clear {
        w.set_id(wx, wy, wz, 0);
        mark_dirty_with_neighbors(&mut dirty, wx, wz);
    }
    // 2) Restore variant voxels
    for &(dx, dy, dz, pidx) in &var.voxels {
        if let Some(&pid) = resolved_ids.get(pidx as usize)
            && pid != 0
        {
            let (wx, wy, wz) = (x0 + dx, y0 + dy, z0 + dz);
            w.set_id(wx, wy, wz, pid);
            mark_dirty_with_neighbors(&mut dirty, wx, wz);
        }
    }
    // 3) Clear & restore block entities inside bounds
    let be_to_rm: Vec<(i32, i32, i32)> = w
        .block_entities
        .keys()
        .copied()
        .filter(|&(bx, by, bz)| {
            bx >= x0 && bx <= x1 && by >= y0 && by <= y1 && bz >= z0 && bz <= z1
        })
        .collect();
    for pos in be_to_rm {
        w.remove_block_entity(pos.0, pos.1, pos.2);
    }
    for (pos, be) in &var.block_entities {
        w.set_block_entity(pos[0], pos[1], pos[2], be.clone());
    }
    // 4) Clear & restore display entities inside bounds
    let b_copy = var.bounds;
    w.retain_display_entities(|de| !de_inside_bounds(de, b_copy));
    for de in &var.display_entities {
        w.push_display_entity(de.clone());
    }

    w.commit_tx();
    w.active_variant_id = Some(var.id.clone());
    let summary = var.summary(Some(&var.id));
    Ok((summary, dirty))
}

pub fn delete_variant(w: &mut World, id: &str) -> Result<usize, String> {
    let before = w.variants.len();
    w.variants.retain(|v| v.id != id);
    if w.variants.len() == before {
        return Err(format!("未找到设计方案分支 '{}'", id));
    }
    if w.active_variant_id.as_deref() == Some(id) {
        w.active_variant_id = None;
    }
    Ok(w.variants.len())
}

pub fn rename_variant(w: &mut World, id: &str, name: &str) -> Result<VariantSummary, String> {
    let clean = name.trim();
    if clean.is_empty() {
        return Err("方案名称不能为空".into());
    }
    let act = w.active_variant_id.clone();
    let v = w
        .variants
        .iter_mut()
        .find(|v| v.id == id)
        .ok_or_else(|| format!("未找到设计方案分支 '{}'", id))?;
    v.name = clean.to_string();
    Ok(v.summary(act.as_deref()))
}

pub type CommitVariantOutput = (VariantSummary, HashSet<(i32, i32)>, usize);

pub fn commit_variant(
    w: &mut World,
    req: &CommitVariantReq,
) -> Result<CommitVariantOutput, String> {
    let target_group = w
        .variants
        .iter()
        .find(|v| v.id == req.id)
        .map(|v| v.group.clone())
        .ok_or_else(|| format!("未找到设计方案分支 '{}'", req.id))?;

    let (summary, dirty) = if w.active_variant_id.as_deref() != Some(req.id.as_str()) {
        apply_variant(w, &req.id)?
    } else {
        let s = w
            .variants
            .iter()
            .find(|v| v.id == req.id)
            .ok_or_else(|| format!("未找到设计方案分支 '{}'", req.id))?
            .summary(Some(&req.id));
        (s, HashSet::new())
    };

    let mut pruned = 0usize;
    if req.prune_others {
        let before = w.variants.len();
        w.variants
            .retain(|v| v.id == req.id || v.group != target_group);
        pruned = before.saturating_sub(w.variants.len());
    }
    Ok((summary, dirty, pruned))
}

#[allow(dead_code)]
pub type CommitVariantAuditOutput = (VariantSummary, HashSet<(i32, i32)>, usize, Value);

/// Commit a variant atomically AND force a post-merge `audit_craft` check so any structural
/// coupling defects introduced by combining branches are immediately surfaced.
#[allow(dead_code)]
pub fn commit_variant_with_audit(
    w: &mut World,
    req: &CommitVariantReq,
) -> Result<CommitVariantAuditOutput, String> {
    let (summary, dirty, pruned) = commit_variant(w, req)?;
    let audit_after = crate::weak_mode::run_craft_audit(w, &json!({}))
        .unwrap_or_else(|e| json!({ "verdict": "UNKNOWN", "error": e }));
    Ok((summary, dirty, pruned, audit_after))
}

/// Render a compact 320x208 JPEG dataURL thumbnail for `bounds` directly on the server
/// (works even when zero Studio browsers are connected!). Returns empty string on error.
pub fn render_variant_thumbnail_data_url(world: &World, bounds: [i32; 6]) -> String {
    let [x0, y0, z0, x1, y1, z1] = bounds;
    let cx = (x0 + x1) as f32 * 0.5 + 0.5;
    let cy = (y0 + y1) as f32 * 0.5 + 0.5;
    let cz = (z0 + z1) as f32 * 0.5 + 0.5;
    let dx = (x1 - x0 + 1).max(1) as f32;
    let dy = (y1 - y0 + 1).max(1) as f32;
    let dz = (z1 - z0 + 1).max(1) as f32;
    let span = dx.max(dy).max(dz).max(6.0);
    let dist = span * 1.48 + 5.5;
    let cam = [
        cx + dist * 0.72,
        cy + dist * 0.56 + dy * 0.14,
        cz + dist * 0.72,
    ];
    let look_at = [cx, cy, cz];
    let max_dist = (dist * 3.5).clamp(96.0, 2048.0);
    let view =
        crate::raycast::CameraView::new(cam, look_at, 46.0, [240, 156], max_dist, "day", None);
    let settings = crate::gpu::RenderSettings::standard();
    let out = crate::raycast::render_camera_rgba_with_meta(world, &view, &settings, None);
    let Some(rgba) = image::ImageBuffer::<image::Rgba<u8>, Vec<u8>>::from_raw(240, 156, out.bytes)
    else {
        return String::new();
    };
    let rgb = image::DynamicImage::ImageRgba8(rgba).to_rgb8();
    let mut jpeg_buf = Cursor::new(Vec::with_capacity(16_384));
    let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg_buf, 78);
    if enc.encode_image(&rgb).is_err() {
        return String::new();
    }
    let bytes = jpeg_buf.into_inner();
    if bytes.is_empty() || bytes.len() > 96_000 {
        return String::new();
    }
    let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
    format!("data:image/jpeg;base64,{}", b64)
}

/// Compute objective + internal audit snapshot for a candidate variant world.
pub fn audit_variant_snapshot(world: &World, bounds: Option<[i32; 6]>) -> VariantAuditSnapshot {
    let audit_val = crate::weak_mode::run_craft_audit(world, &json!({})).unwrap_or(Value::Null);
    let verdict = audit_val
        .get("verdict")
        .and_then(|v| v.as_str())
        .unwrap_or("UNKNOWN")
        .to_string();
    let craft_score = audit_val
        .get("craft_score")
        .and_then(|v| v.as_i64())
        .unwrap_or(0);
    let craft_grade = audit_val
        .get("craft_grade")
        .and_then(|v| v.as_str())
        .unwrap_or("N/A")
        .to_string();
    let blocking_codes: Vec<String> = audit_val
        .get("blocking_defects")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|d| {
                    d.get("code")
                        .and_then(|c| c.as_str())
                        .map(|s| s.to_string())
                })
                .collect()
        })
        .unwrap_or_default();

    let eff_b = bounds.or_else(|| world.occupied_bounds()).unwrap_or([0; 6]);
    let [x0, y0, z0, x1, y1, z1] = eff_b;
    let mut block_count = 0usize;
    let mut non_cube = 0usize;
    let mut states: HashSet<u16> = HashSet::new();
    let mut min_y = i32::MAX;
    let mut max_y = i32::MIN;

    let cx0 = x0.div_euclid(16);
    let cx1 = x1.div_euclid(16);
    let cz0 = z0.div_euclid(16);
    let cz1 = z1.div_euclid(16);
    let sy0 = y0.div_euclid(16);
    let sy1 = y1.div_euclid(16);
    for cx in cx0..=cx1 {
        for cz in cz0..=cz1 {
            let Some(col) = world.chunks.get(&(cx, cz)) else {
                continue;
            };
            let bx0 = cx * 16;
            let bz0 = cz * 16;
            for (&sy, sec) in col.sections.range(sy0..=sy1) {
                if sec.non_air == 0 {
                    continue;
                }
                let by0 = sy * 16;
                for ly in 0..16usize {
                    let wy = by0 + ly as i32;
                    if wy < y0 || wy > y1 {
                        continue;
                    }
                    for lz in 0..16usize {
                        let wz = bz0 + lz as i32;
                        if wz < z0 || wz > z1 {
                            continue;
                        }
                        for lx in 0..16usize {
                            let wx = bx0 + lx as i32;
                            if wx < x0 || wx > x1 {
                                continue;
                            }
                            let id = sec.get(lx, ly, lz);
                            if id == 0 {
                                continue;
                            }
                            block_count += 1;
                            states.insert(id);
                            if wy < min_y {
                                min_y = wy;
                            }
                            if wy > max_y {
                                max_y = wy;
                            }
                            if !matches!(
                                world.palette.vis(id).shape,
                                crate::palette::BlockShape::FullCube
                                    | crate::palette::BlockShape::Fluid { .. }
                            ) {
                                non_cube += 1;
                            }
                        }
                    }
                }
            }
        }
    }
    let height_span = if block_count > 0 {
        max_y - min_y + 1
    } else {
        0
    };
    let non_cube_pct = if block_count > 0 {
        ((non_cube as f64 / block_count as f64) * 1000.0).round() / 10.0
    } else {
        0.0
    };
    VariantAuditSnapshot {
        verdict,
        craft_score,
        craft_grade,
        blocking_count: blocking_codes.len(),
        blocking_codes,
        block_count,
        unique_states: states.len(),
        height_span,
        non_cube_pct,
    }
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct DraftVariantCandidateSpec {
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub axis: String,
    #[serde(default)]
    pub axis_value: String,
    #[serde(default)]
    pub note: String,
    /// JSON object merged over `base spec` when `spec` is provided (or `replace_blocks` args in region mode)
    #[serde(default)]
    pub args_override: Value,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct DraftVariantsReq {
    #[serde(default)]
    pub world_id: Option<String>,
    #[serde(default)]
    pub group: String,
    /// Number of variants to draft (clamped 2..=4, default 3)
    #[serde(default = "def_draft_count")]
    pub count: usize,
    /// Meaningful architectural axes to sample (e.g. `["roof_profile"]`, `["palette_shift"]`, `["eave_overhang"]`, `["roof_height"]`, `["massing_setback"]`)
    #[serde(default)]
    pub axes: Vec<String>,
    /// Optional `ouranix_build_structure` base arguments to vary across candidates
    #[serde(default)]
    pub spec: Option<Value>,
    /// Optional region `[x0, y0, z0, x1, y1, z1]` (required if `spec` is omitted and world has multiple regions)
    #[serde(default)]
    pub bounds: Option<[i32; 6]>,
    /// Optional explicit candidate overrides instead of automatic axis expansion
    #[serde(default)]
    pub candidates: Vec<DraftVariantCandidateSpec>,
    /// Time budget in milliseconds (default 10000, max 25000)
    #[serde(default = "def_draft_budget_ms")]
    pub budget_ms: u64,
    /// Whether to render server-side 320x208 JPEG thumbnails (default true)
    #[serde(default = "def_true")]
    pub render_thumbs: bool,
    /// Whether to immediately apply the recommended candidate into the live world (default false)
    #[serde(default)]
    pub apply_recommended: bool,
}

fn def_draft_count() -> usize {
    3
}
fn def_draft_budget_ms() -> u64 {
    10_000
}
fn def_true() -> bool {
    true
}

#[derive(Debug, Clone)]
pub struct DraftVariantsOutput {
    pub group: String,
    pub bounds: [i32; 6],
    pub variants: Vec<DesignVariant>,
    pub recommended_variant_id: Option<String>,
    pub elapsed_ms: u64,
}

/// Resolve `"@<part_id>.<prop>"` references inside a JSON value against `world.parts`.
fn resolve_world_part_refs(world: &World, val: &Value) -> Value {
    match val {
        Value::String(s) if s.starts_with('@') => {
            if let Some((pid, prop)) = s[1..].split_once('.')
                && let Some(part) = world.parts.get(pid)
            {
                let [x0, y0, z0, x1, y1, z1] = part.bounds;
                let resolved = match prop {
                    "top_y" => Some(y1 + 1),
                    "roof_y" => Some(y1),
                    "min_y" | "base_y" => Some(y0),
                    "max_y" => Some(y1),
                    "cx" => Some((x0 + x1) / 2),
                    "cz" => Some((z0 + z1) / 2),
                    "w" => Some(x1 - x0 + 1),
                    "h" => Some(y1 - y0 + 1),
                    "d" => Some(z1 - z0 + 1),
                    _ => None,
                };
                if let Some(n) = resolved {
                    return json!(n);
                }
            }
            val.clone()
        }
        Value::Array(arr) => Value::Array(
            arr.iter()
                .map(|v| resolve_world_part_refs(world, v))
                .collect(),
        ),
        Value::Object(map) => {
            let mut out = serde_json::Map::with_capacity(map.len());
            for (k, v) in map {
                out.insert(k.clone(), resolve_world_part_refs(world, v));
            }
            Value::Object(out)
        }
        _ => val.clone(),
    }
}

fn merge_json_object(base: &Value, over: &Value) -> Value {
    let mut out = base.as_object().cloned().unwrap_or_default();
    if let Some(ov) = over.as_object() {
        for (k, v) in ov {
            out.insert(k.clone(), v.clone());
        }
    }
    Value::Object(out)
}

fn build_auto_candidates_for_spec(
    base_spec: &Value,
    axes: &[String],
    count: usize,
) -> Vec<DraftVariantCandidateSpec> {
    let kind = base_spec
        .get("kind")
        .and_then(|v| v.as_str())
        .unwrap_or("hall_box")
        .to_ascii_lowercase();
    let primary_axis = axes
        .first()
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_default();
    let base_h = base_spec.get("h").and_then(|v| v.as_i64()).unwrap_or(7);
    let base_overhang = base_spec
        .get("overhang")
        .and_then(|v| v.as_f64())
        .unwrap_or(1.5);

    let mut cands: Vec<DraftVariantCandidateSpec> = match (kind.as_str(), primary_axis.as_str()) {
        ("parametric_roof", "" | "roof_profile" | "profile") => vec![
            DraftVariantCandidateSpec {
                label: "方案 A · 舒展凹曲坡顶".into(),
                axis: "roof_profile".into(),
                axis_value: "concave".into(),
                note: "经典反宇凹曲线，檐口轻盈舒展".into(),
                args_override: json!({ "profile": "concave", "overhang": base_overhang.max(2.0) }),
            },
            DraftVariantCandidateSpec {
                label: "方案 B · 挺拔直坡悬山顶".into(),
                axis: "roof_profile".into(),
                axis_value: "straight".into(),
                note: "利落折线坡顶，立面几何轮廓更硬朗".into(),
                args_override: json!({ "profile": "straight", "h": (base_h + 1).min(24), "overhang": 1.5 }),
            },
            DraftVariantCandidateSpec {
                label: "方案 C · 饱满弧顶 / 缓坡挑檐".into(),
                axis: "roof_profile".into(),
                axis_value: "convex".into(),
                note: "饱满圆弧体量，收头厚重稳实".into(),
                args_override: json!({ "profile": "convex", "overhang": 1.0 }),
            },
            DraftVariantCandidateSpec {
                label: "方案 D · 高耸急坡顶".into(),
                axis: "roof_profile".into(),
                axis_value: "steep_concave".into(),
                note: "拉高屋脊强化天际线存在感".into(),
                args_override: json!({ "profile": "concave", "h": (base_h + 4).min(28), "overhang": 2.5 }),
            },
        ],
        ("east_asian_roof", "" | "roof_profile" | "style" | "eave_layers") => vec![
            DraftVariantCandidateSpec {
                label: "方案 A · 歇山飞檐顶".into(),
                axis: "east_asian_style".into(),
                axis_value: "xieshan".into(),
                note: "经典九脊歇山，山花透空有层次".into(),
                args_override: json!({ "style": "xieshan" }),
            },
            DraftVariantCandidateSpec {
                label: "方案 B · 庑殿重檐顶".into(),
                axis: "east_asian_style".into(),
                axis_value: "wudian".into(),
                note: "四坡正脊庑殿，礼制感与庄重度更高".into(),
                args_override: json!({ "style": "wudian", "h": (base_h + 2).min(26) }),
            },
            DraftVariantCandidateSpec {
                label: "方案 C · 悬山轻盈民居顶".into(),
                axis: "east_asian_style".into(),
                axis_value: "xuanshan".into(),
                note: "双坡悬山出挑，尺度轻巧利落".into(),
                args_override: json!({ "style": "xuanshan", "h": (base_h - 1).max(4) }),
            },
            DraftVariantCandidateSpec {
                label: "方案 D · 攒尖亭阁顶".into(),
                axis: "east_asian_style".into(),
                axis_value: "cuanjian".into(),
                note: "四向收尖宝顶，适合水榭与角楼地标".into(),
                args_override: json!({ "style": "cuanjian", "h": (base_h + 3).min(28) }),
            },
        ],
        ("roof_spire", "" | "spire_shape" | "roof_profile") => vec![
            DraftVariantCandidateSpec {
                label: "方案 A · 弧线收束尖顶".into(),
                axis: "spire_shape".into(),
                axis_value: "curved".into(),
                note: "优雅内收弧线塔尖".into(),
                args_override: json!({ "shape": "curved" }),
            },
            DraftVariantCandidateSpec {
                label: "方案 B · 哥特锐锥尖顶".into(),
                axis: "spire_shape".into(),
                axis_value: "conical".into(),
                note: "高耸直线锐锥，天际线更锋利".into(),
                args_override: json!({ "shape": "conical", "h": (base_h + 3).min(36) }),
            },
            DraftVariantCandidateSpec {
                label: "方案 C · 穹弧洋葱顶".into(),
                axis: "spire_shape".into(),
                axis_value: "onion".into(),
                note: "饱满鼓腹穹顶，轮廓识别度高".into(),
                args_override: json!({ "shape": "onion" }),
            },
            DraftVariantCandidateSpec {
                label: "方案 D · 叠涩阶梯塔顶".into(),
                axis: "spire_shape".into(),
                axis_value: "stepped".into(),
                note: "逐层退台叠涩，节奏感鲜明".into(),
                args_override: json!({ "shape": "stepped" }),
            },
        ],
        ("hall_box", "" | "massing_setback" | "massing") => vec![
            DraftVariantCandidateSpec {
                label: "方案 A · 悬挑二楼 + 南门廊".into(),
                axis: "massing_setback".into(),
                axis_value: "jetty_porch".into(),
                note: "二层外挑形成阴影腰线，门廊层次丰富".into(),
                args_override: json!({ "jetty": true, "porch_side": "south", "detail_level": "high" }),
            },
            DraftVariantCandidateSpec {
                label: "方案 B · 退台观景露台".into(),
                axis: "massing_setback".into(),
                axis_value: "balcony_open".into(),
                note: "取消悬挑改为开放露台与通透立面".into(),
                args_override: json!({ "jetty": false, "balcony_side": "south", "porch_side": "south", "detail_level": "high" }),
            },
            DraftVariantCandidateSpec {
                label: "方案 C · 高挑体量 + 深窗套".into(),
                axis: "massing_setback".into(),
                axis_value: "tall_formal".into(),
                note: "拉高层高 3 格增强主立面纵深比例".into(),
                args_override: json!({ "jetty": true, "h": (base_h + 3).min(24), "porch_side": "south", "detail_level": "high" }),
            },
            DraftVariantCandidateSpec {
                label: "方案 D · 紧凑低矮尺度".into(),
                axis: "massing_setback".into(),
                axis_value: "compact".into(),
                note: "压低层高更贴近民居与街区配楼比例".into(),
                args_override: json!({ "jetty": false, "h": (base_h - 2).max(6), "porch_side": "south", "detail_level": "high" }),
            },
        ],
        ("plinth", _) => vec![
            DraftVariantCandidateSpec {
                label: "方案 A · 低矮贴地台基 (1 格)".into(),
                axis: "plinth_height".into(),
                axis_value: "h=1".into(),
                note: "与街道齐平，入户无台阶阻隔".into(),
                args_override: json!({ "h": 1 }),
            },
            DraftVariantCandidateSpec {
                label: "方案 B · 标准礼制台基 (2 格)".into(),
                axis: "plinth_height".into(),
                axis_value: "h=2".into(),
                note: "稳重石基抬升主体视线".into(),
                args_override: json!({ "h": 2 }),
            },
            DraftVariantCandidateSpec {
                label: "方案 C · 高台基座 (4 格)".into(),
                axis: "plinth_height".into(),
                axis_value: "h=4".into(),
                note: "适合主殿/坡地地标，压场感强".into(),
                args_override: json!({ "h": 4 }),
            },
        ],
        (_, "palette_shift" | "palette" | "material") => vec![
            DraftVariantCandidateSpec {
                label: "方案 A · 暖砂岩 / 红砖体系".into(),
                axis: "palette_shift".into(),
                axis_value: "warm_brick".into(),
                note: "暖红陶砖 + 深板岩瓦，温暖复古".into(),
                args_override: json!({ "wall": "bricks", "roof": "deepslate_tiles", "block": "deepslate_tiles", "trim": "spruce_planks" }),
            },
            DraftVariantCandidateSpec {
                label: "方案 B · 冷青灰石砖 + 氧化铜".into(),
                axis: "palette_shift".into(),
                axis_value: "cool_stone_copper".into(),
                note: "浅灰石砖 + 氧化青铜顶，清爽古典".into(),
                args_override: json!({ "wall": "stone_bricks", "roof": "oxidized_cut_copper", "block": "oxidized_cut_copper", "trim": "polished_deepslate" }),
            },
            DraftVariantCandidateSpec {
                label: "方案 C · 粉墙黛瓦东方素色".into(),
                axis: "palette_shift".into(),
                axis_value: "plaster_slate".into(),
                note: "高明度白灰墙 + 深黛瓦，反差克制".into(),
                args_override: json!({ "wall": "calcite", "roof": "deepslate_tile_slab", "block": "deepslate_tiles", "trim": "dark_oak_planks" }),
            },
            DraftVariantCandidateSpec {
                label: "方案 D · 砂岩浅暖 + 赤陶屋顶".into(),
                axis: "palette_shift".into(),
                axis_value: "sandstone_terracotta".into(),
                note: "明亮砂岩立面 + 陶土暖顶".into(),
                args_override: json!({ "wall": "smooth_sandstone", "roof": "terracotta", "block": "terracotta", "trim": "stripped_oak_log" }),
            },
        ],
        (_, "eave_overhang" | "overhang") => vec![
            DraftVariantCandidateSpec {
                label: "方案 A · 紧凑收檐 (overhang=1.0)".into(),
                axis: "eave_overhang".into(),
                axis_value: "1.0".into(),
                note: "檐口利落克制，避免遮挡二层采光".into(),
                args_override: json!({ "overhang": 1.0 }),
            },
            DraftVariantCandidateSpec {
                label: "方案 B · 均衡出檐 (overhang=2.0)".into(),
                axis: "eave_overhang".into(),
                axis_value: "2.0".into(),
                note: "标准深挑檐阴影，比例最均衡".into(),
                args_override: json!({ "overhang": 2.0 }),
            },
            DraftVariantCandidateSpec {
                label: "方案 C · 深挑飞檐 (overhang=3.0)".into(),
                axis: "eave_overhang".into(),
                axis_value: "3.0".into(),
                note: "大出檐营造强檐下阴影与灰空间".into(),
                args_override: json!({ "overhang": 3.0 }),
            },
        ],
        _ => vec![
            DraftVariantCandidateSpec {
                label: "方案 A · 基准比例".into(),
                axis: "proportion_height".into(),
                axis_value: format!("h={}", base_h),
                note: "保持原始体量比例".into(),
                args_override: json!({ "h": base_h }),
            },
            DraftVariantCandidateSpec {
                label: "方案 B · 挺拔加高 (+3 格)".into(),
                axis: "proportion_height".into(),
                axis_value: format!("h={}", (base_h + 3).min(36)),
                note: "拉高垂直尺度增强地标感".into(),
                args_override: json!({ "h": (base_h + 3).min(36) }),
            },
            DraftVariantCandidateSpec {
                label: "方案 C · 舒展压低 (-2 格)".into(),
                axis: "proportion_height".into(),
                axis_value: format!("h={}", (base_h - 2).max(4)),
                note: "压低体量更舒展贴地".into(),
                args_override: json!({ "h": (base_h - 2).max(4) }),
            },
            DraftVariantCandidateSpec {
                label: "方案 D · 细化雕饰 (high)".into(),
                axis: "detail_level".into(),
                axis_value: "high".into(),
                note: "开启高密度结构细部与收边".into(),
                args_override: json!({ "detail_level": "high", "h": (base_h + 1).min(36) }),
            },
        ],
    };
    cands.truncate(count.clamp(2, 4));
    cands
}

fn find_dominant_full_cube_block(world: &World, bounds: [i32; 6]) -> Option<String> {
    let [x0, y0, z0, x1, y1, z1] = bounds;
    let mut counts: HashMap<u16, usize> = HashMap::new();
    let cx0 = x0.div_euclid(16);
    let cx1 = x1.div_euclid(16);
    let cz0 = z0.div_euclid(16);
    let cz1 = z1.div_euclid(16);
    let sy0 = y0.div_euclid(16);
    let sy1 = y1.div_euclid(16);
    for cx in cx0..=cx1 {
        for cz in cz0..=cz1 {
            let Some(col) = world.chunks.get(&(cx, cz)) else {
                continue;
            };
            let bx0 = cx * 16;
            let bz0 = cz * 16;
            for (&sy, sec) in col.sections.range(sy0..=sy1) {
                if sec.non_air == 0 {
                    continue;
                }
                let by0 = sy * 16;
                for ly in 0..16usize {
                    let wy = by0 + ly as i32;
                    if wy < y0 || wy > y1 {
                        continue;
                    }
                    for lz in 0..16usize {
                        let wz = bz0 + lz as i32;
                        if wz < z0 || wz > z1 {
                            continue;
                        }
                        for lx in 0..16usize {
                            let wx = bx0 + lx as i32;
                            if wx < x0 || wx > x1 {
                                continue;
                            }
                            let id = sec.get(lx, ly, lz);
                            if id == 0 {
                                continue;
                            }
                            let vis = world.palette.vis(id);
                            if matches!(vis.shape, crate::palette::BlockShape::FullCube)
                                && !matches!(
                                    vis.base_name.as_str(),
                                    "grass_block" | "dirt" | "bedrock" | "stone" | "water" | "air"
                                )
                            {
                                *counts.entry(id).or_insert(0) += 1;
                            }
                        }
                    }
                }
            }
        }
    }
    counts
        .into_iter()
        .max_by_key(|&(_, c)| c)
        .map(|(id, _)| world.palette.vis(id).base_name.clone())
}

/// Append objective comparative trade-off deltas (height, block count, detail %, blocking defects)
/// directly onto each drafted variant's `note` so human choices are grounded in real measurements.
fn annotate_variant_tradeoffs(variants: &mut [DesignVariant]) {
    if variants.len() < 2 {
        return;
    }
    let base_blocks = variants[0].voxels.len() as i64;
    let base_h = variants[0]
        .audit
        .as_ref()
        .map(|a| a.height_span)
        .unwrap_or(0);
    let base_det = variants[0]
        .audit
        .as_ref()
        .map(|a| a.non_cube_pct)
        .unwrap_or(0.0);

    for (idx, v) in variants.iter_mut().enumerate() {
        let Some(ref a) = v.audit else {
            continue;
        };
        let mut tags: Vec<String> = Vec::new();
        if idx == 0 {
            tags.push(format!(
                "基准: 高{}格 · {}方块 · 细节{:.1}%",
                a.height_span, a.block_count, a.non_cube_pct
            ));
        } else {
            let dh = a.height_span - base_h;
            let db = v.voxels.len() as i64 - base_blocks;
            let dd = a.non_cube_pct - base_det;
            let h_txt = if dh == 0 {
                format!("高{}格(同高)", a.height_span)
            } else {
                format!("高{}格({:+}格)", a.height_span, dh)
            };
            let b_txt = format!("方块{:+}格", db);
            let d_txt = if dd.abs() >= 0.5 {
                format!("细节{:.1}%({:+.1}%)", a.non_cube_pct, dd)
            } else {
                format!("细节{:.1}%", a.non_cube_pct)
            };
            tags.push(format!("{} · {} · {}", h_txt, b_txt, d_txt));
        }
        if a.blocking_count > 0 {
            tags.push(format!("阻塞缺陷{}", a.blocking_count));
        } else {
            tags.push("物理门禁0缺陷".to_string());
        }
        let delta_str = tags.join(" ｜ ");
        if v.note.is_empty() {
            v.note = delta_str;
        } else {
            v.note = format!("{}（{}）", v.note, delta_str);
        }
    }
}

/// Engine-side multi-axis variant drafter running off-lock on isolated clones of `base_world`.
/// Produces 2..=4 real `DesignVariant` snapshots with server-rendered thumbnails, objective
/// audit metrics, and computed trade-off diffs.
pub fn draft_variants_on_snapshot(
    base_world: &World,
    req: &DraftVariantsReq,
) -> Result<DraftVariantsOutput, String> {
    let t0 = Instant::now();
    let count = req.count.clamp(2, 4);
    let budget_ms = req.budget_ms.clamp(1_000, 25_000);
    let ts = now_unix();
    let group = if req.group.trim().is_empty() {
        format!("draft-{}", ts)
    } else {
        req.group.trim().to_string()
    };

    // Determine candidate list & build mode (structure spec vs region palette/weathering)
    let mut drafted_worlds: Vec<(DraftVariantCandidateSpec, World, Option<[i32; 6]>)> = Vec::new();
    let mut union_bounds: Option<[i32; 6]> = req.bounds.map(|b| {
        [
            b[0].min(b[3]),
            b[1].min(b[4]),
            b[2].min(b[5]),
            b[0].max(b[3]),
            b[1].max(b[4]),
            b[2].max(b[5]),
        ]
    });

    if let Some(ref raw_spec) = req.spec {
        let resolved_base = resolve_world_part_refs(base_world, raw_spec);
        let cands: Vec<DraftVariantCandidateSpec> = if !req.candidates.is_empty() {
            req.candidates.iter().take(4).cloned().collect()
        } else {
            build_auto_candidates_for_spec(&resolved_base, &req.axes, count)
        };

        for (i, mut cand) in cands.into_iter().enumerate() {
            if i >= 2 && t0.elapsed().as_millis() as u64 >= budget_ms {
                break;
            }
            let mut w_clone = base_world.clone_for_studio(false);
            let merged_args = resolve_world_part_refs(
                &w_clone,
                &merge_json_object(&resolved_base, &cand.args_override),
            );
            crate::ops::op_build_structure_with_report(&mut w_clone, &merged_args)
                .map_err(|e| format!("方案 {} 构建失败: {}", i + 1, e))?;
            let tx_b = w_clone.last_tx_bounds;
            if let Some(tb) = tx_b {
                let padded = [
                    tb[0] - 1,
                    tb[1] - 1,
                    tb[2] - 1,
                    tb[3] + 1,
                    tb[4] + 1,
                    tb[5] + 1,
                ];
                let _ = crate::resolve::resolve_world(&mut w_clone, Some(padded), true, true, true);
                union_bounds = Some(match union_bounds {
                    Some(u) => [
                        u[0].min(padded[0]),
                        u[1].min(padded[1]),
                        u[2].min(padded[2]),
                        u[3].max(padded[3]),
                        u[4].max(padded[4]),
                        u[5].max(padded[5]),
                    ],
                    None => padded,
                });
            }
            if cand.label.trim().is_empty() {
                let ch = (b'A' + (i as u8 % 26)) as char;
                cand.label = format!("方案 {}", ch);
            }
            drafted_worlds.push((cand, w_clone, tx_b));
        }
    } else {
        // Region-based mode: branch A keeps original, B/C/D apply clean CIELAB/weathering variations inside bounds!
        let region_b = union_bounds
            .or(base_world.arch_edit_bounds)
            .or_else(|| base_world.occupied_bounds())
            .ok_or_else(|| {
                "当前场景为空，请先建造主体或传入 `spec` 参数再生成多分支方案。".to_string()
            })?;
        union_bounds = Some(region_b);
        let dom_block = find_dominant_full_cube_block(base_world, region_b)
            .unwrap_or_else(|| "stone_bricks".to_string());

        let region_cands: Vec<DraftVariantCandidateSpec> = if !req.candidates.is_empty() {
            req.candidates.iter().take(4).cloned().collect()
        } else {
            let mut list = vec![
                DraftVariantCandidateSpec {
                    label: "方案 A · 当前原稿".into(),
                    axis: "region_palette".into(),
                    axis_value: "original".into(),
                    note: "保留当前体素与材质状态".into(),
                    args_override: Value::Null,
                },
                DraftVariantCandidateSpec {
                    label: "方案 B · 自然风化做旧 (Baked AO)".into(),
                    axis: "region_palette".into(),
                    axis_value: "baked_ao_weathering".into(),
                    note: format!("基于 {} 自动叠加 AO 阴影肌理", dom_block),
                    args_override: json!({
                        "from": dom_block,
                        "to_palette": [dom_block, "andesite", "cracked_stone_bricks", "cobblestone"],
                        "gradient_mode": "baked_ao",
                        "only_exposed": true,
                        "exclude_gravity": true,
                        "full_cubes_only": true,
                        "bounds": region_b
                    }),
                },
                DraftVariantCandidateSpec {
                    label: "方案 C · 暖陶砖石换装".into(),
                    axis: "region_palette".into(),
                    axis_value: "warm_terracotta".into(),
                    note: format!("将主墙 {} 替换为暖色陶砖渐变", dom_block),
                    args_override: json!({
                        "from": dom_block,
                        "to_palette": ["bricks", "terracotta", "granite", "mud_bricks"],
                        "gradient_mode": "baked_ao",
                        "only_exposed": true,
                        "exclude_gravity": true,
                        "full_cubes_only": true,
                        "bounds": region_b
                    }),
                },
                DraftVariantCandidateSpec {
                    label: "方案 D · 高明度白灰素墙".into(),
                    axis: "region_palette".into(),
                    axis_value: "light_plaster".into(),
                    note: format!("将主墙 {} 替换为浅灰白粉墙体系", dom_block),
                    args_override: json!({
                        "from": dom_block,
                        "to_palette": ["calcite", "diorite", "smooth_quartz", "white_concrete"],
                        "gradient_mode": "baked_ao",
                        "only_exposed": true,
                        "exclude_gravity": true,
                        "full_cubes_only": true,
                        "bounds": region_b
                    }),
                },
            ];
            list.truncate(count);
            list
        };

        for (i, cand) in region_cands.into_iter().enumerate() {
            if i >= 2 && t0.elapsed().as_millis() as u64 >= budget_ms {
                break;
            }
            let mut w_clone = base_world.clone_for_studio(false);
            if cand.args_override.is_object() {
                let _ = crate::ops_geom::op_replace_blocks(&mut w_clone, &cand.args_override);
                let _ =
                    crate::resolve::resolve_world(&mut w_clone, Some(region_b), true, true, true);
            }
            drafted_worlds.push((cand, w_clone, Some(region_b)));
        }
    }

    let final_bounds = union_bounds
        .or_else(|| base_world.occupied_bounds())
        .ok_or_else(|| "无法确定分支选区边界".to_string())?;

    // Extract uniform-bounds DesignVariants, run audits, and render server-side thumbnails!
    let mut variants: Vec<DesignVariant> = Vec::with_capacity(drafted_worlds.len());
    for (i, (cand, mut w_clone, _tx_b)) in drafted_worlds.into_iter().enumerate() {
        let audit_snap = audit_variant_snapshot(&w_clone, Some(final_bounds));
        let thumb = if req.render_thumbs {
            render_variant_thumbnail_data_url(&w_clone, final_bounds)
        } else {
            String::new()
        };
        let vid = format!("var-{}-{}-{}", ts, i + 1, (b'a' + (i as u8 % 26)) as char);
        let save_req = SaveVariantReq {
            world_id: None,
            id: Some(vid),
            name: cand.label.clone(),
            group: group.clone(),
            bounds: Some(final_bounds),
            thumbnail: thumb,
            axis: cand.axis.clone(),
            axis_value: cand.axis_value.clone(),
            note: cand.note.clone(),
            source: "engine".to_string(),
            audit: Some(audit_snap),
        };
        let _ = save_variant(&mut w_clone, &save_req)?;
        if let Some(mut v) = w_clone.variants.pop() {
            v.parent_rev = base_world.revision;
            variants.push(v);
        }
    }

    annotate_variant_tradeoffs(&mut variants);

    // Pick audit-recommended candidate (lowest blocking count first, then highest craft_score)
    let recommended_variant_id = variants
        .iter()
        .min_by(|a, b| {
            let ab = a.audit.as_ref().map(|x| x.blocking_count).unwrap_or(99);
            let bb = b.audit.as_ref().map(|x| x.blocking_count).unwrap_or(99);
            let ascore = a.audit.as_ref().map(|x| x.craft_score).unwrap_or(0);
            let bscore = b.audit.as_ref().map(|x| x.craft_score).unwrap_or(0);
            ab.cmp(&bb).then_with(|| bscore.cmp(&ascore))
        })
        .map(|v| v.id.clone());

    Ok(DraftVariantsOutput {
        group,
        bounds: final_bounds,
        variants,
        recommended_variant_id,
        elapsed_ms: t0.elapsed().as_millis() as u64,
    })
}

/// Insert drafted variants into the live `World` (evicting oldest non-active branches if needed
/// to stay within `MAX_VARIANTS = 24`).
pub fn insert_drafted_variants(w: &mut World, drafted: Vec<DesignVariant>) -> Vec<VariantSummary> {
    const MAX_VARIANTS: usize = 24;
    for v in drafted {
        if let Some(existing) = w.variants.iter_mut().find(|x| x.id == v.id) {
            *existing = v;
        } else {
            while w.variants.len() >= MAX_VARIANTS {
                if let Some(pos) = w
                    .variants
                    .iter()
                    .position(|x| w.active_variant_id.as_deref() != Some(x.id.as_str()))
                {
                    w.variants.remove(pos);
                } else {
                    w.variants.remove(0);
                }
            }
            w.variants.push(v);
        }
    }
    list_variants(w)
}

// ============================================================================
// PART 2: DISPLAY ENTITY MICRO-SCULPT STUDIO HELPERS + MCFUNCTION GENERATOR
// ============================================================================

#[derive(Debug, Clone, Deserialize)]
pub struct DisplayUpdateReq {
    #[serde(default)]
    pub world_id: Option<String>,
    pub id: String,
    #[serde(default)]
    pub pos: Option<[f64; 3]>,
    #[serde(default)]
    pub scale: Option<[f32; 3]>,
    #[serde(default)]
    pub yaw: Option<f32>,
    #[serde(default)]
    pub pitch: Option<f32>,
    #[serde(default)]
    pub roll: Option<f32>,
    #[serde(default)]
    pub translation: Option<[f32; 3]>,
    #[serde(default)]
    pub block_spec: Option<String>,
    #[serde(default)]
    pub item_id: Option<String>,
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub text_color: Option<String>,
    #[serde(default)]
    pub bold: Option<bool>,
    #[serde(default)]
    pub background: Option<i32>,
    #[serde(default)]
    pub billboard: Option<String>,
    #[serde(default)]
    pub bright: Option<bool>,
    #[serde(default)]
    pub view_range: Option<f32>,
    #[serde(default)]
    pub tag: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DisplayMirrorReq {
    #[serde(default)]
    pub world_id: Option<String>,
    /// Target a single entity by `id` OR a whole group by `tag`
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub tag: Option<String>,
    /// "duplicate" | "mirror_x" | "mirror_z" | "radial4"
    #[serde(default = "def_dup_mode")]
    pub mode: String,
    /// Mirror / radial pivot `[ox, oz]` (defaults to `[0.5, 0.5]`)
    #[serde(default)]
    pub origin: Option<[f64; 2]>,
    /// Offset `[dx, dy, dz]` for `mode == "duplicate"` (default `[1.0, 0.0, 0.0]`)
    #[serde(default)]
    pub offset: Option<[f64; 3]>,
}
fn def_dup_mode() -> String {
    "duplicate".to_string()
}

pub fn update_display_entity(
    w: &mut World,
    req: &DisplayUpdateReq,
) -> Result<DisplayEntity, String> {
    let idx = w
        .display_entities
        .iter()
        .position(|d| d.id == req.id)
        .ok_or_else(|| format!("未找到展示实体 '{}'", req.id))?;
    let mut updated = w.display_entities[idx].clone();
    if let Some(p) = req.pos {
        updated.pos = p;
    }
    if let Some(s) = req.scale {
        updated.scale = [
            s[0].clamp(0.02, 24.0),
            s[1].clamp(0.02, 24.0),
            s[2].clamp(0.02, 24.0),
        ];
    }
    if let Some(v) = req.yaw {
        updated.yaw = v;
    }
    if let Some(v) = req.pitch {
        updated.pitch = v;
    }
    if let Some(v) = req.roll {
        updated.roll = v;
    }
    if let Some(t) = req.translation {
        updated.translation = t;
    }
    if let Some(ref b) = req.block_spec {
        let trimmed = b.trim();
        if !trimmed.is_empty() {
            let (norm, _) = w.palette.normalize_spec_for(trimmed, w.mc_version);
            updated.block_spec = norm;
        }
    }
    if let Some(ref it) = req.item_id {
        updated.item_id = it.trim().to_string();
    }
    if let Some(ref tx) = req.text {
        updated.text = tx.clone();
    }
    if let Some(ref tc) = req.text_color {
        updated.text_color = tc.trim().to_string();
    }
    if let Some(b) = req.bold {
        updated.bold = b;
    }
    if let Some(bg) = req.background {
        updated.background = bg;
    }
    if let Some(ref bb) = req.billboard {
        let bbl = bb.trim().to_lowercase();
        if matches!(bbl.as_str(), "fixed" | "vertical" | "horizontal" | "center") {
            updated.billboard = bbl;
        }
    }
    if let Some(br) = req.bright {
        updated.bright = br;
    }
    if let Some(vr) = req.view_range {
        updated.view_range = vr.clamp(0.25, 16.0);
    }
    if let Some(ref tg) = req.tag {
        updated.tag = tg.trim().to_string();
    }

    w.begin_tx("微调展示实体", false);
    w.replace_display_entity_at(idx, updated.clone());
    w.commit_tx();
    Ok(updated)
}

pub fn mirror_or_duplicate_display_entities(
    w: &mut World,
    req: &DisplayMirrorReq,
) -> Result<Vec<DisplayEntity>, String> {
    let sources: Vec<DisplayEntity> =
        if let Some(id) = req.id.as_deref().filter(|s| !s.trim().is_empty()) {
            w.display_entities
                .iter()
                .filter(|d| d.id == id)
                .cloned()
                .collect()
        } else if let Some(tag) = req.tag.as_deref().filter(|s| !s.trim().is_empty()) {
            w.display_entities
                .iter()
                .filter(|d| d.tag == tag)
                .cloned()
                .collect()
        } else {
            return Err("请指定要复制或镜像的展示实体 `id` 或分组 `tag`！".into());
        };
    if sources.is_empty() {
        return Err("未找到匹配的展示实体！".into());
    }

    let mode = req.mode.trim().to_lowercase();
    let [ox, oz] = req.origin.unwrap_or([0.5, 0.5]);
    let [off_x, off_y, off_z] = req.offset.unwrap_or([1.0, 0.0, 0.0]);
    let ts = now_unix();
    let base_seq = w.display_entities.len();
    let mut created: Vec<DisplayEntity> = Vec::new();

    for (i, src) in sources.iter().enumerate() {
        match mode.as_str() {
            "mirror_x" => {
                let mut c = src.clone();
                c.id = format!("de-mx-{}-{}", ts, base_seq + created.len() + i + 1);
                c.pos[0] = 2.0 * ox - src.pos[0];
                c.yaw = -src.yaw;
                c.roll = -src.roll;
                created.push(c);
            }
            "mirror_z" => {
                let mut c = src.clone();
                c.id = format!("de-mz-{}-{}", ts, base_seq + created.len() + i + 1);
                c.pos[2] = 2.0 * oz - src.pos[2];
                c.yaw = 180.0 - src.yaw;
                c.roll = -src.roll;
                created.push(c);
            }
            "radial4" => {
                let dx = src.pos[0] - ox;
                let dz = src.pos[2] - oz;
                for k in 1..=3 {
                    let mut c = src.clone();
                    c.id = format!("de-r4-{}-{}-{}", ts, base_seq + created.len() + i + 1, k);
                    let (nx, nz) = match k {
                        1 => (-dz, dx),
                        2 => (-dx, -dz),
                        _ => (dz, -dx),
                    };
                    c.pos[0] = ox + nx;
                    c.pos[2] = oz + nz;
                    c.yaw = (src.yaw + 90.0 * k as f32) % 360.0;
                    created.push(c);
                }
            }
            _ => {
                let mut c = src.clone();
                c.id = format!("de-cp-{}-{}", ts, base_seq + created.len() + i + 1);
                c.pos[0] += off_x;
                c.pos[1] += off_y;
                c.pos[2] += off_z;
                created.push(c);
            }
        }
    }

    w.begin_tx(&format!("展示实体:{}", mode), false);
    for c in &created {
        w.push_display_entity(c.clone());
    }
    w.commit_tx();
    Ok(created)
}

#[derive(Debug, Clone, Deserialize)]
pub struct DisplayMcFunctionReq {
    #[serde(default)]
    pub world_id: Option<String>,
    /// Optional single entity ID or grouping tag (if both empty, exports all Display Entities!)
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub tag: Option<String>,
    /// Optional preset generator: "displays" (default) | "invisible_frame" | "armor_stand"
    #[serde(default = "def_mcf_kind")]
    pub preset: String,
    /// Coordinates for `invisible_frame` / `armor_stand` helper presets
    #[serde(default)]
    pub pos: Option<[f64; 3]>,
    #[serde(default)]
    pub item_id: Option<String>,
    /// Item frame facing: 0=down,1=up,2=north,3=south,4=west,5=east (default 3=south)
    #[serde(default)]
    pub facing: Option<u8>,
    /// Armor stand yaw & pose preset: "holding_sword" | "hanging_lantern" | "pointing" | "sitting" | "custom"
    #[serde(default)]
    pub pose: Option<String>,
    #[serde(default)]
    pub small: Option<bool>,
}
fn def_mcf_kind() -> String {
    "displays".to_string()
}

fn format_block_state_snbt(spec: &str) -> String {
    let trimmed = spec.trim();
    if let Some(lb) = trimmed.find('[') {
        let name = crate::io_guard::sanitize_mc_resource_id(&trimmed[..lb], "minecraft:stone");
        let props_raw = trimmed[lb + 1..].trim_end_matches(']');
        let props: Vec<String> = props_raw
            .split(',')
            .filter_map(|kv| {
                let (k, v) = kv.split_once('=')?;
                let ks = crate::io_guard::sanitize_mc_resource_id(k, "");
                if ks.is_empty() {
                    return None;
                }
                let vs = crate::io_guard::escape_snbt_single_line(v.trim());
                Some(format!("{}:\"{}\"", ks, vs))
            })
            .collect();
        if props.is_empty() {
            format!("{{Name:\"{}\"}}", name)
        } else {
            format!("{{Name:\"{}\",Properties:{{{}}}}}", name, props.join(","))
        }
    } else {
        let name = crate::io_guard::sanitize_mc_resource_id(trimmed, "minecraft:stone");
        format!("{{Name:\"{}\"}}", name)
    }
}

fn sanitize_mc_text_color(raw: &str) -> String {
    let clean: String = raw
        .trim()
        .chars()
        .filter(|&c| c.is_ascii_alphanumeric() || c == '_' || c == '#')
        .take(16)
        .collect();
    if clean.is_empty() {
        "white".to_string()
    } else {
        clean
    }
}

/// Generate clean, copy-ready Minecraft Java `.mcfunction` summon commands for Display Entities,
/// Invisible Fixed Item Frames, and Poseable Invisible/Small Armor Stands!
pub fn generate_creative_mcfunction(w: &World, req: &DisplayMcFunctionReq) -> String {
    let ver = w.mc_version;
    let is_120 = matches!(ver, McVersion::V1_20_1);
    let is_1215_plus = matches!(ver, McVersion::V1_21_11 | McVersion::V26_3);
    let preset = req.preset.trim().to_lowercase();
    let mut lines: Vec<String> = Vec::new();
    lines.push(format!(
        "# Ouranix v{} Creative Detail Commands (Target: MC {})",
        env!("CARGO_PKG_VERSION"),
        ver.as_str()
    ));

    if preset == "invisible_frame" {
        let p = req.pos.unwrap_or([0.5, 65.0, 0.5]);
        let item_raw = req
            .item_id
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("minecraft:lantern");
        let item_clean = crate::io_guard::sanitize_mc_resource_id(item_raw, "minecraft:lantern");
        let item_full = if item_clean.contains(':') {
            item_clean
        } else {
            format!("minecraft:{}", item_clean)
        };
        let facing = req.facing.unwrap_or(3).min(5);
        let item_nbt = if is_120 {
            format!("{{id:\"{}\",Count:1b}}", item_full)
        } else {
            format!("{{id:\"{}\",count:1}}", item_full)
        };
        lines.push(
            "# 隐形固定展示框 (Invisible + Fixed Item Frame — 可做盘子/挂件/门环/书桌道具)".into(),
        );
        lines.push(format!(
            "summon minecraft:item_frame {:.2} {:.2} {:.2} {{Invisible:1b,Fixed:1b,Facing:{}b,Item:{}}}",
            p[0], p[1], p[2], facing, item_nbt
        ));
        return lines.join("\n");
    }

    if preset == "armor_stand" {
        let p = req.pos.unwrap_or([0.5, 64.0, 0.5]);
        let item_raw = req
            .item_id
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("minecraft:lantern");
        let item_clean = crate::io_guard::sanitize_mc_resource_id(item_raw, "minecraft:lantern");
        let item_full = if item_clean.contains(':') {
            item_clean
        } else {
            format!("minecraft:{}", item_clean)
        };
        let small = if req.small.unwrap_or(true) {
            "1b"
        } else {
            "0b"
        };
        let pose_name = req
            .pose
            .as_deref()
            .unwrap_or("holding_sword")
            .to_lowercase();
        let pose_nbt = match pose_name.as_str() {
            "hanging_lantern" => "{RightArm:[-90f,0f,0f],Head:[0f,0f,0f]}",
            "pointing" => "{RightArm:[-75f,-15f,0f],LeftArm:[15f,0f,0f]}",
            "sitting" => "{RightLeg:[-85f,12f,0f],LeftLeg:[-85f,-12f,0f],RightArm:[-35f,0f,0f]}",
            _ => "{RightArm:[-30f,0f,-10f],Head:[5f,0f,0f]}",
        };
        let equip_nbt = if is_1215_plus {
            format!("equipment:{{mainhand:{{id:\"{}\",count:1}}}}", item_full)
        } else if is_120 {
            format!("HandItems:[{{id:\"{}\",Count:1b}},{{}}]", item_full)
        } else {
            format!("HandItems:[{{id:\"{}\",count:1}},{{}}]", item_full)
        };
        lines.push(
            "# 隐形定姿微缩盔甲架 (Poseable Invisible Armor Stand — 挂灯/武器架/微缩雕塑道具)"
                .into(),
        );
        lines.push(format!(
            "summon minecraft:armor_stand {:.2} {:.2} {:.2} {{Invisible:1b,Small:{},NoGravity:1b,Invulnerable:1b,ShowArms:1b,NoBasePlate:1b,{},Pose:{}}}",
            p[0], p[1], p[2], small, equip_nbt, pose_nbt
        ));
        return lines.join("\n");
    }

    // Default: Export Display Entities (filtered by id or tag, or all)
    let list: Vec<&DisplayEntity> =
        if let Some(id) = req.id.as_deref().filter(|s| !s.trim().is_empty()) {
            w.display_entities.iter().filter(|d| d.id == id).collect()
        } else if let Some(tag) = req.tag.as_deref().filter(|s| !s.trim().is_empty()) {
            w.display_entities.iter().filter(|d| d.tag == tag).collect()
        } else {
            w.display_entities.iter().collect()
        };

    if list.is_empty() {
        lines.push(
            "# 当前世界暂无展示实体 — 在 Ouranix Studio 3D 视口中点击放置后再生成命令。".into(),
        );
        return lines.join("\n");
    }

    for de in list {
        let safe_kind = match de.kind.as_str() {
            "item_display" => "item_display",
            "text_display" => "text_display",
            _ => "block_display",
        };
        let safe_billboard = match de.billboard.as_str() {
            "vertical" => "vertical",
            "horizontal" => "horizontal",
            "center" => "center",
            _ => "fixed",
        };
        let q = euler_to_quat_mc(de.yaw, de.pitch, de.roll);
        let tr = format!(
            "transformation:{{left_rotation:[{:.4}f,{:.4}f,{:.4}f,{:.4}f],right_rotation:[0f,0f,0f,1f],scale:[{:.3}f,{:.3}f,{:.3}f],translation:[{:.3}f,{:.3}f,{:.3}f]}}",
            q[0],
            q[1],
            q[2],
            q[3],
            de.scale[0],
            de.scale[1],
            de.scale[2],
            de.translation[0],
            de.translation[1],
            de.translation[2]
        );
        let bright_s = if de.bright {
            ",brightness:{block:15,sky:15}"
        } else {
            ""
        };
        let tag_s = if de.tag.trim().is_empty() {
            String::new()
        } else {
            format!(
                ",Tags:[\"{}\"]",
                crate::io_guard::escape_snbt_single_line(&de.tag)
            )
        };
        let extra = match safe_kind {
            "item_display" => {
                let it = if de.item_id.is_empty() {
                    "minecraft:nether_star"
                } else {
                    &de.item_id
                };
                let clean_it =
                    crate::io_guard::sanitize_mc_resource_id(it, "minecraft:nether_star");
                let full_it = if clean_it.contains(':') {
                    clean_it
                } else {
                    format!("minecraft:{}", clean_it)
                };
                if is_120 {
                    format!(
                        ",item:{{id:\"{}\",Count:1b}},item_display:\"fixed\"",
                        full_it
                    )
                } else {
                    format!(
                        ",item:{{id:\"{}\",count:1}},item_display:\"fixed\"",
                        full_it
                    )
                }
            }
            "text_display" => {
                let esc = crate::io_guard::escape_snbt_single_line(&de.text);
                let col = sanitize_mc_text_color(&de.text_color);
                if is_1215_plus {
                    format!(
                        ",text:{{text:\"{}\",color:\"{}\",bold:{}}},background:{}",
                        esc, col, de.bold, de.background
                    )
                } else {
                    format!(
                        ",text:'{{\"text\":\"{}\",\"color\":\"{}\",\"bold\":{}}}',background:{}",
                        esc, col, de.bold, de.background
                    )
                }
            }
            _ => {
                let bs = if de.block_spec.is_empty() {
                    "minecraft:gold_block"
                } else {
                    &de.block_spec
                };
                format!(",block_state:{}", format_block_state_snbt(bs))
            }
        };
        lines.push(format!(
            "summon minecraft:{} {:.3} {:.3} {:.3} {{{},billboard:\"{}\",view_range:{:.2}f{}{}{}}}",
            safe_kind,
            de.pos[0],
            de.pos[1],
            de.pos[2],
            tr,
            safe_billboard,
            de.view_range,
            bright_s,
            tag_s,
            extra
        ));
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn test_design_variants_branch_switch_and_display_studio() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let mut w = World::new(&assets);
        let slate = w.palette.get_or_insert("deepslate_tiles");
        let terra = w.palette.get_or_insert("orange_terracotta");
        let gold = w.palette.get_or_insert("gold_block");

        // Build Roof Variant A (deepslate_tiles) inside [0..=4, 70..=72, 0..=4]
        for x in 0..=4 {
            for z in 0..=4 {
                w.set_id(x, 70, z, slate);
            }
        }
        let var_a = save_variant(
            &mut w,
            &SaveVariantReq {
                world_id: None,
                id: None,
                name: "方案 A · 深板岩顶".into(),
                group: "主屋顶".into(),
                bounds: Some([0, 70, 0, 4, 72, 4]),
                thumbnail: String::new(),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(var_a.block_count, 25);

        // Edit roof to Variant B (terracotta + gold ridge + a block_display finial)
        for x in 0..=4 {
            for z in 0..=4 {
                w.set_id(x, 70, z, terra);
            }
            w.set_id(x, 71, 2, gold);
        }
        w.push_display_entity(DisplayEntity {
            id: "de-finial-1".into(),
            kind: "block_display".into(),
            pos: [2.5, 72.2, 2.5],
            scale: [0.4, 1.2, 0.4],
            yaw: 45.0,
            pitch: 0.0,
            roll: 0.0,
            translation: [0.0, 0.0, 0.0],
            block_spec: "minecraft:gold_block".into(),
            item_id: String::new(),
            text: String::new(),
            text_color: "white".into(),
            bold: false,
            background: 0x40000000,
            billboard: "fixed".into(),
            bright: true,
            view_range: 2.5,
            glow_color: None,
            tag: "roof_finial".into(),
        });
        let var_b = save_variant(
            &mut w,
            &SaveVariantReq {
                world_id: None,
                id: None,
                name: "方案 B · 赤陶金脊顶".into(),
                group: "主屋顶".into(),
                bounds: Some([0, 70, 0, 4, 72, 4]),
                thumbnail: String::new(),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(var_b.block_count, 30);
        assert_eq!(var_b.display_count, 1);

        // Switch losslessly back to Variant A -> gold ridge & display finial vanish, deepslate restored!
        let (sw_a, _) = apply_variant(&mut w, &var_a.id).unwrap();
        assert!(sw_a.active);
        assert_eq!(w.get_id(2, 70, 2), slate);
        assert_eq!(w.get_id(2, 71, 2), 0);
        assert!(w.display_entities.is_empty());

        // Switch back to Variant B -> terracotta + gold ridge + finial restored!
        let (sw_b, _) = apply_variant(&mut w, &var_b.id).unwrap();
        assert!(sw_b.active);
        assert_eq!(w.get_id(2, 70, 2), terra);
        assert_eq!(w.get_id(2, 71, 2), gold);
        assert_eq!(w.display_entities.len(), 1);

        // Ctrl+Z Undo MUST undo even a variant switch cleanly!
        assert!(w.undo().is_some());
        assert_eq!(w.get_id(2, 70, 2), slate);
        assert!(w.redo().is_some());
        assert_eq!(w.get_id(2, 70, 2), terra);

        // Display Entity studio: update + mirror_x + mcfunction generation!
        let upd = update_display_entity(
            &mut w,
            &DisplayUpdateReq {
                world_id: None,
                id: "de-finial-1".into(),
                pos: Some([3.25, 72.5, 2.5]),
                scale: Some([0.5, 1.5, 0.5]),
                yaw: Some(30.0),
                pitch: Some(15.0),
                roll: None,
                translation: None,
                block_spec: None,
                item_id: None,
                text: None,
                text_color: None,
                bold: None,
                background: None,
                billboard: None,
                bright: None,
                view_range: None,
                tag: None,
            },
        )
        .unwrap();
        assert!((upd.pos[0] - 3.25).abs() < 1e-6);

        let mirrored = mirror_or_duplicate_display_entities(
            &mut w,
            &DisplayMirrorReq {
                world_id: None,
                id: Some("de-finial-1".into()),
                tag: None,
                mode: "mirror_x".into(),
                origin: Some([2.5, 2.5]),
                offset: None,
            },
        )
        .unwrap();
        assert_eq!(mirrored.len(), 1);
        assert!((mirrored[0].pos[0] - 1.75).abs() < 1e-6);
        assert!((mirrored[0].yaw - (-30.0)).abs() < 1e-5);

        let mcf_de = generate_creative_mcfunction(
            &w,
            &DisplayMcFunctionReq {
                world_id: None,
                id: None,
                tag: None,
                preset: "displays".into(),
                pos: None,
                item_id: None,
                facing: None,
                pose: None,
                small: None,
            },
        );
        assert!(mcf_de.contains("summon minecraft:block_display"));

        let mcf_frame = generate_creative_mcfunction(
            &w,
            &DisplayMcFunctionReq {
                world_id: None,
                id: None,
                tag: None,
                preset: "invisible_frame".into(),
                pos: Some([1.5, 65.0, 2.5]),
                item_id: Some("golden_apple".into()),
                facing: Some(1),
                pose: None,
                small: None,
            },
        );
        assert!(mcf_frame.contains("Invisible:1b,Fixed:1b"));

        let mcf_stand = generate_creative_mcfunction(
            &w,
            &DisplayMcFunctionReq {
                world_id: None,
                id: None,
                tag: None,
                preset: "armor_stand".into(),
                pos: Some([1.5, 64.0, 2.5]),
                item_id: Some("lantern".into()),
                facing: None,
                pose: Some("hanging_lantern".into()),
                small: Some(true),
            },
        );
        assert!(
            mcf_stand.contains("minecraft:armor_stand")
                && mcf_stand.contains("Invisible:1b,Small:1b")
        );

        // Commit Variant B with prune_others=true!
        let (_, _, pruned) = commit_variant(
            &mut w,
            &CommitVariantReq {
                world_id: None,
                id: var_b.id.clone(),
                prune_others: true,
            },
        )
        .unwrap();
        assert_eq!(pruned, 1);
        assert_eq!(w.variants.len(), 1);
    }

    #[test]
    fn test_adversarial_creative_mcfunction_injection_blocked() {
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let mut w = World::new(&assets);
        w.push_display_entity(DisplayEntity {
            id: "evil-1".into(),
            kind: "text_display\nop @a".into(),
            pos: [0.0, 64.0, 0.0],
            scale: [1.0, 1.0, 1.0],
            yaw: 0.0,
            pitch: 0.0,
            roll: 0.0,
            translation: [0.0, 0.0, 0.0],
            block_spec: "minecraft:stone\nop @a[x=\"1\"]".into(),
            item_id: "minecraft:lantern\nop @a".into(),
            text: "Hello\"}\nop @a\r\nkill @e".into(),
            text_color: "gold\"}\nop @a".into(),
            bold: true,
            background: 0,
            billboard: "center\nop @a".into(),
            bright: true,
            view_range: 2.0,
            glow_color: None,
            tag: "bad\"tag\nop @a".into(),
        });
        // Also add an actual text_display with injected newline text
        w.push_display_entity(DisplayEntity {
            id: "evil-2".into(),
            kind: "text_display".into(),
            pos: [1.0, 64.0, 0.0],
            scale: [1.0, 1.0, 1.0],
            yaw: 0.0,
            pitch: 0.0,
            roll: 0.0,
            translation: [0.0, 0.0, 0.0],
            block_spec: String::new(),
            item_id: String::new(),
            text: "Sign\"\\\nop @a".into(),
            text_color: "gold\nkill @e".into(),
            bold: false,
            background: 0,
            billboard: "center".into(),
            bright: true,
            view_range: 2.0,
            glow_color: None,
            tag: "t1\nkill @a".into(),
        });

        let mcf = generate_creative_mcfunction(
            &w,
            &DisplayMcFunctionReq {
                world_id: None,
                id: None,
                tag: None,
                preset: "displays".into(),
                pos: None,
                item_id: None,
                facing: None,
                pose: None,
                small: None,
            },
        );
        // Header comment + exactly 2 summon lines; NEVER an injected `op @a` or `kill @e` line!
        let cmd_lines: Vec<&str> = mcf.lines().filter(|l| !l.starts_with('#')).collect();
        assert_eq!(
            cmd_lines.len(),
            2,
            "Newline injection created extra commands: {}",
            mcf
        );
        for line in &cmd_lines {
            assert!(
                line.starts_with("summon minecraft:"),
                "Unexpected command line: {}",
                line
            );
        }

        let frame_mcf = generate_creative_mcfunction(
            &w,
            &DisplayMcFunctionReq {
                world_id: None,
                id: None,
                tag: None,
                preset: "invisible_frame".into(),
                pos: Some([0.0, 64.0, 0.0]),
                item_id: Some("minecraft:lantern\nop @a".into()),
                facing: Some(3),
                pose: None,
                small: None,
            },
        );
        let frame_cmds: Vec<&str> = frame_mcf.lines().filter(|l| !l.starts_with('#')).collect();
        assert_eq!(
            frame_cmds.len(),
            1,
            "Item frame newline injection leaked: {}",
            frame_mcf
        );
    }

    #[test]
    fn test_engine_draft_variants_thumbs_tradeoffs_and_ovz_persistence() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let mut w = World::new_with_auto_mc_jar(&assets, false);
        // Build a base hall first
        let _ = crate::ops::op_build_structure_with_report(
            &mut w,
            &json!({
                "kind": "hall_box",
                "cx": 0, "y": 64, "cz": 0,
                "w": 13, "h": 9, "d": 11,
                "wall": "bricks", "trim": "spruce_planks",
                "porch_side": "south", "detail_level": "high"
            }),
        )
        .unwrap();

        let draft = draft_variants_on_snapshot(
            &w,
            &DraftVariantsReq {
                group: "roof_study".into(),
                count: 3,
                axes: vec!["roof_profile".into()],
                spec: Some(json!({
                    "kind": "parametric_roof",
                    "cx": 0, "y": 73, "cz": 0,
                    "w": 15, "d": 13, "h": 6,
                    "roof": "deepslate_tiles", "trim": "spruce_planks"
                })),
                render_thumbs: true,
                budget_ms: 15_000,
                ..Default::default()
            },
        )
        .unwrap();

        assert_eq!(draft.variants.len(), 3);
        assert!(draft.recommended_variant_id.is_some());
        for v in &draft.variants {
            assert_eq!(v.group, "roof_study");
            assert_eq!(v.source, "engine");
            assert!(
                v.thumbnail.starts_with("data:image/jpeg;base64,"),
                "missing server thumbnail"
            );
            assert!(v.audit.is_some());
            assert!(!v.note.is_empty());
        }

        // Insert into world, persist to OUR3 .ouranix bytes, and decode into a fresh world!
        let rec_id = draft.recommended_variant_id.clone().unwrap();
        let _ = insert_drafted_variants(&mut w, draft.variants);
        w.active_variant_id = Some(rec_id.clone());

        let ovz = crate::projects::encode_world_ovz(&w).unwrap();
        let mut restored = World::new_with_auto_mc_jar(&assets, false);
        crate::projects::decode_world_ovz(&mut restored, &ovz).unwrap();
        assert_eq!(restored.variants.len(), 3);
        assert_eq!(restored.active_variant_id.as_deref(), Some(rec_id.as_str()));
        assert!(
            restored.variants[0]
                .thumbnail
                .starts_with("data:image/jpeg;base64,")
        );
        assert!(restored.variants[0].audit.is_some());

        // Commit variant with mandatory post-merge audit
        let (summary, _dirty, pruned, audit_after) = commit_variant_with_audit(
            &mut restored,
            &CommitVariantReq {
                world_id: None,
                id: rec_id,
                prune_others: true,
            },
        )
        .unwrap();
        assert_eq!(pruned, 2);
        assert_eq!(restored.variants.len(), 1);
        assert!(
            audit_after.get("verdict").is_some(),
            "missing post-merge audit: {}",
            audit_after
        );
        assert!(summary.active);
    }
}
