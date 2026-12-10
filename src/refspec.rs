// Copyright (c) 2026 Ouranix Contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Persisted Reference Specification (`ouranix.refspec.v1`) and executable audit contract.
//!
//! Bridges single-image / multi-view reference analysis (`analyze_ref`, `analyze_multiview`)
//! into an on-disk `projects/<world_id>/refspec.json` artifact, SHA-256 recipe/part hashes,
//! and enforceable `audit_craft` checks (`bays`, `datum`, `pitch`, and visual diff verification).

use crate::base_atlas::{sha256_bytes_hex, sha256_file_hex};
use crate::craft_eval::{RhythmSymmetryReport, RoofSilhouetteReport, is_arch_voxel};
use crate::palette::BlockShape;
use crate::projects::{now_unix, sanitize_world_id, write_file_atomic};
use crate::world::World;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

pub const REFSPEC_SCHEMA_V1: &str = "ouranix.refspec.v1";

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct RefSourceImage {
    pub path: String,
    pub sha256: String,
    #[serde(default = "default_view")]
    pub view: String,
    #[serde(default)]
    pub resolution: [u32; 2],
    #[serde(default)]
    pub aspect_ratio: f32,
}

fn default_view() -> String {
    "single".to_string()
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct RefDatumSpec {
    pub y_ground: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y_plinth: Option<i32>,
    pub y_eave: i32,
    pub y_ridge: i32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub band_ys: Vec<i32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct RefPitchSpec {
    pub roof_pitch_deg: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step_recipe: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct RefWorkflowProgress {
    #[serde(default)]
    pub graybox_verified: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub graybox_revision: Option<u64>,
    #[serde(default)]
    pub diff_checked: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_diff_revision: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_diff_iou_pct: Option<f32>,
    #[serde(default)]
    pub diff_check_count: u32,
}

/// Persisted architectural reference contract stored in `projects/<world_id>/refspec.json`,
/// embedded into `.ouranix` snapshots, and linked by SHA-256 from build parts and `.recipe.json`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RefSpec {
    #[serde(default = "default_refspec_schema")]
    pub schema: String,
    #[serde(default)]
    pub world_id: String,
    #[serde(default)]
    pub updated_at: u64,
    #[serde(default)]
    pub sources: Vec<RefSourceImage>,
    /// Declared/measured primary facade horizontal bay count (e.g. 3, 5, 7).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bays: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bay_confidence: Option<f32>,
    /// Declared/measured elevation datum table (ground / plinth / eave / ridge).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub datum: Option<RefDatumSpec>,
    /// Declared/measured dominant roof pitch angle & MC step recipe.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pitch: Option<RefPitchSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub symmetry_score_pct: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recommended_dims_whd: Option<[i32; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub declared_pose: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hull_status: Option<String>,
    #[serde(default)]
    pub workflow: RefWorkflowProgress,
    /// Deterministic SHA-256 of canonical structural specification (sources + bays + datum + pitch).
    #[serde(default)]
    pub refspec_sha256: String,
}

fn default_refspec_schema() -> String {
    REFSPEC_SCHEMA_V1.to_string()
}

impl Default for RefSpec {
    fn default() -> Self {
        Self {
            schema: default_refspec_schema(),
            world_id: String::new(),
            updated_at: 0,
            sources: Vec::new(),
            bays: None,
            bay_confidence: None,
            datum: None,
            pitch: None,
            symmetry_score_pct: None,
            recommended_dims_whd: None,
            declared_pose: None,
            hull_status: None,
            workflow: RefWorkflowProgress::default(),
            refspec_sha256: String::new(),
        }
    }
}

pub fn pitch_deg_to_profile(deg: f32) -> &'static str {
    if deg < 15.0 {
        "flat"
    } else if deg < 32.0 {
        "gentle"
    } else if deg < 55.0 {
        "pitched"
    } else if deg < 69.0 {
        "steep"
    } else {
        "spire"
    }
}

impl RefSpec {
    /// Deterministic SHA-256 fingerprint over the structural specification (excluding volatile
    /// timestamps and diff workflow counters so identical photo calibrations share one hash).
    pub fn compute_hash(&self) -> String {
        let canonical = json!({
            "schema": self.schema,
            "sources": self.sources.iter().map(|s| json!({
                "sha256": s.sha256,
                "view": s.view,
                "resolution": s.resolution,
            })).collect::<Vec<_>>(),
            "bays": self.bays,
            "datum": self.datum,
            "pitch": self.pitch,
            "recommended_dims_whd": self.recommended_dims_whd,
            "declared_pose": self.declared_pose,
        });
        let bytes = serde_json::to_vec(&canonical).unwrap_or_default();
        sha256_bytes_hex(&bytes)
    }

    pub fn refresh_hash(&mut self) {
        if self.schema.trim().is_empty() {
            self.schema = REFSPEC_SCHEMA_V1.to_string();
        }
        self.updated_at = now_unix();
        self.refspec_sha256 = self.compute_hash();
    }

    /// Build a persisted `RefSpec` directly from `analyze_reference_image` metadata.
    pub fn from_analyze_ref(
        world_id: &str,
        ref_path: &Path,
        meta: &Value,
        declared_pose: Option<String>,
        existing: Option<&RefSpec>,
    ) -> Self {
        let img_sha = sha256_file_hex(ref_path).unwrap_or_default();
        let res_w = meta["source_resolution"][0].as_u64().unwrap_or(0) as u32;
        let res_h = meta["source_resolution"][1].as_u64().unwrap_or(0) as u32;
        let aspect = meta["aspect_ratio"].as_f64().unwrap_or(1.0) as f32;
        let arch = &meta["architectural_structure"];
        let geom = &meta["single_view_geometry"];

        let bays = arch["detected_horizontal_bays"]
            .as_u64()
            .filter(|&b| b >= 1)
            .map(|b| b as usize);
        let bay_confidence = arch["bay_rhythm_confidence"].as_f64().map(|v| v as f32);
        let symmetry_score_pct = arch["symmetry_score_pct"].as_f64().map(|v| v as f32);

        let datum = arch.get("suggested_y_datum_table").and_then(|dt| {
            let y_ground = dt.get("y_ground")?.as_i64()? as i32;
            let y_eave = dt.get("y_eave")?.as_i64()? as i32;
            let y_ridge = dt.get("y_ridge")?.as_i64()? as i32;
            let y_plinth = dt
                .get("y_plinth")
                .and_then(|v| v.as_i64())
                .map(|v| v as i32);
            let band_ys = dt
                .get("detected_band_ys")
                .and_then(|v| v.as_array())
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_i64().map(|n| n as i32))
                        .collect()
                })
                .unwrap_or_default();
            Some(RefDatumSpec {
                y_ground,
                y_plinth,
                y_eave,
                y_ridge,
                band_ys,
            })
        });

        let pitch = arch["roof_pitch_deg"].as_f64().map(|deg| {
            let d = deg as f32;
            RefPitchSpec {
                roof_pitch_deg: d,
                step_recipe: arch["mc_roof_step_recipe"].as_str().map(|s| s.to_string()),
                profile: Some(pitch_deg_to_profile(d).to_string()),
            }
        });

        let recommended_dims_whd = geom
            .get("recommended_scale_blocks")
            .and_then(|v| v.as_array())
            .and_then(|a| {
                if a.len() == 3 {
                    Some([
                        a[0].as_i64()? as i32,
                        a[1].as_i64()? as i32,
                        a[2].as_i64()? as i32,
                    ])
                } else {
                    None
                }
            });

        let mut spec = Self {
            schema: REFSPEC_SCHEMA_V1.to_string(),
            world_id: sanitize_world_id(world_id),
            updated_at: now_unix(),
            sources: vec![RefSourceImage {
                path: ref_path.to_string_lossy().to_string(),
                sha256: img_sha,
                view: declared_pose
                    .clone()
                    .unwrap_or_else(|| "single".to_string()),
                resolution: [res_w, res_h],
                aspect_ratio: aspect,
            }],
            bays,
            bay_confidence,
            datum,
            pitch,
            symmetry_score_pct,
            recommended_dims_whd,
            declared_pose,
            hull_status: existing.and_then(|e| e.hull_status.clone()),
            workflow: existing.map(|e| e.workflow.clone()).unwrap_or_default(),
            refspec_sha256: String::new(),
        };
        spec.refresh_hash();
        spec
    }

    /// Build a persisted `RefSpec` from multi-view analysis metadata (`analyze_multiview` or degraded `visual_hull`).
    pub fn from_multiview(
        world_id: &str,
        views: &[crate::vision::MultiViewInput],
        meta: &Value,
        declared_pose: Option<String>,
        hull_status: Option<String>,
        existing: Option<&RefSpec>,
    ) -> Self {
        let mut sources = Vec::with_capacity(views.len());
        for v in views {
            let p = Path::new(&v.path);
            let sha = sha256_file_hex(p).unwrap_or_default();
            sources.push(RefSourceImage {
                path: v.path.clone(),
                sha256: sha,
                view: if v.view.trim().is_empty() {
                    "unknown".to_string()
                } else {
                    v.view.trim().to_ascii_lowercase()
                },
                resolution: [0, 0],
                aspect_ratio: 0.0,
            });
        }

        // Prefer front/primary view structure entry from `per_view_geometry` or `structure_only.views`
        let per_views = meta
            .get("per_view_geometry")
            .or_else(|| meta.pointer("/structure_only/views"))
            .and_then(|v| v.as_array());
        let primary_entry = per_views.and_then(|arr| {
            arr.iter()
                .find(|item| {
                    item.get("view")
                        .and_then(|v| v.as_str())
                        .is_some_and(|s| s.eq_ignore_ascii_case("front"))
                })
                .or_else(|| arr.first())
        });
        let arch = primary_entry
            .and_then(|e| {
                e.get("structure")
                    .or_else(|| e.get("architectural_structure"))
            })
            .unwrap_or(&Value::Null);

        let bays = arch["detected_horizontal_bays"]
            .as_u64()
            .filter(|&b| b >= 1)
            .map(|b| b as usize);
        let bay_confidence = arch["bay_rhythm_confidence"].as_f64().map(|v| v as f32);
        let symmetry_score_pct = arch["symmetry_score_pct"].as_f64().map(|v| v as f32);

        let datum = arch.get("suggested_y_datum_table").and_then(|dt| {
            let y_ground = dt.get("y_ground")?.as_i64()? as i32;
            let y_eave = dt.get("y_eave")?.as_i64()? as i32;
            let y_ridge = dt.get("y_ridge")?.as_i64()? as i32;
            let y_plinth = dt
                .get("y_plinth")
                .and_then(|v| v.as_i64())
                .map(|v| v as i32);
            let band_ys = dt
                .get("detected_band_ys")
                .and_then(|v| v.as_array())
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_i64().map(|n| n as i32))
                        .collect()
                })
                .unwrap_or_default();
            Some(RefDatumSpec {
                y_ground,
                y_plinth,
                y_eave,
                y_ridge,
                band_ys,
            })
        });

        let pitch = arch["roof_pitch_deg"].as_f64().map(|deg| {
            let d = deg as f32;
            RefPitchSpec {
                roof_pitch_deg: d,
                step_recipe: arch["mc_roof_step_recipe"].as_str().map(|s| s.to_string()),
                profile: Some(pitch_deg_to_profile(d).to_string()),
            }
        });

        let recommended_dims_whd = meta
            .get("recommended_3d_scale_blocks")
            .or_else(|| meta.get("derived_dims_whd"))
            .and_then(|v| v.as_array())
            .and_then(|a| {
                if a.len() == 3 {
                    Some([
                        a[0].as_i64()? as i32,
                        a[1].as_i64()? as i32,
                        a[2].as_i64()? as i32,
                    ])
                } else {
                    None
                }
            });

        let mut spec = Self {
            schema: REFSPEC_SCHEMA_V1.to_string(),
            world_id: sanitize_world_id(world_id),
            updated_at: now_unix(),
            sources,
            bays,
            bay_confidence,
            datum,
            pitch,
            symmetry_score_pct,
            recommended_dims_whd,
            declared_pose,
            hull_status,
            workflow: existing.map(|e| e.workflow.clone()).unwrap_or_default(),
            refspec_sha256: String::new(),
        };
        spec.refresh_hash();
        spec
    }

    /// Apply explicit calibration/override fields from `set_refspec` (keeps unspecified fields intact).
    pub fn apply_patch<F>(&mut self, patch: &Value, resolve_file: F) -> Result<(), String>
    where
        F: Fn(&str) -> Result<PathBuf, String>,
    {
        if let Some(ref_img) = patch
            .get("reference_image")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let resolved = resolve_file(ref_img)?;
            let sha = sha256_file_hex(&resolved).unwrap_or_default();
            let view = patch
                .get("view")
                .or_else(|| patch.get("pose"))
                .and_then(|v| v.as_str())
                .unwrap_or("single")
                .trim()
                .to_string();
            if !self
                .sources
                .iter()
                .any(|s| !sha.is_empty() && s.sha256 == sha)
            {
                self.sources.push(RefSourceImage {
                    path: resolved.to_string_lossy().to_string(),
                    sha256: sha,
                    view,
                    resolution: [0, 0],
                    aspect_ratio: 0.0,
                });
            }
        }
        if let Some(b) = patch.get("bays") {
            if b.is_null() {
                self.bays = None;
            } else if let Some(n) = b.as_u64() {
                self.bays = if n == 0 { None } else { Some(n as usize) };
            }
        }
        if let Some(d) = patch.get("datum") {
            if d.is_null() {
                self.datum = None;
            } else if let Some(obj) = d.as_object() {
                let y_ground = obj
                    .get("y_ground")
                    .and_then(|v| v.as_i64())
                    .ok_or("refspec.datum requires integer `y_ground`")?
                    as i32;
                let y_eave = obj
                    .get("y_eave")
                    .and_then(|v| v.as_i64())
                    .ok_or("refspec.datum requires integer `y_eave`")?
                    as i32;
                let y_ridge = obj
                    .get("y_ridge")
                    .and_then(|v| v.as_i64())
                    .ok_or("refspec.datum requires integer `y_ridge`")?
                    as i32;
                let y_plinth = obj
                    .get("y_plinth")
                    .and_then(|v| v.as_i64())
                    .map(|v| v as i32);
                let band_ys = obj
                    .get("band_ys")
                    .or_else(|| obj.get("detected_band_ys"))
                    .and_then(|v| v.as_array())
                    .map(|a| {
                        a.iter()
                            .filter_map(|x| x.as_i64().map(|n| n as i32))
                            .collect()
                    })
                    .unwrap_or_default();
                self.datum = Some(RefDatumSpec {
                    y_ground,
                    y_plinth,
                    y_eave,
                    y_ridge,
                    band_ys,
                });
            }
        }
        if let Some(p) = patch.get("pitch") {
            if p.is_null() {
                self.pitch = None;
            } else if let Some(deg) = p.as_f64() {
                let d = deg as f32;
                self.pitch = Some(RefPitchSpec {
                    roof_pitch_deg: d,
                    step_recipe: None,
                    profile: Some(pitch_deg_to_profile(d).to_string()),
                });
            } else if let Some(obj) = p.as_object() {
                let deg = obj
                    .get("roof_pitch_deg")
                    .or_else(|| obj.get("deg"))
                    .and_then(|v| v.as_f64())
                    .ok_or("refspec.pitch requires numeric `roof_pitch_deg`")?
                    as f32;
                self.pitch = Some(RefPitchSpec {
                    roof_pitch_deg: deg,
                    step_recipe: obj
                        .get("step_recipe")
                        .or_else(|| obj.get("mc_roof_step_recipe"))
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string()),
                    profile: obj
                        .get("profile")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string())
                        .or_else(|| Some(pitch_deg_to_profile(deg).to_string())),
                });
            }
        } else if let Some(deg) = patch.get("roof_pitch_deg").and_then(|v| v.as_f64()) {
            let d = deg as f32;
            self.pitch = Some(RefPitchSpec {
                roof_pitch_deg: d,
                step_recipe: None,
                profile: Some(pitch_deg_to_profile(d).to_string()),
            });
        }
        if let Some(pose) = patch
            .get("declared_pose")
            .or_else(|| patch.get("pose"))
            .and_then(|v| v.as_str())
        {
            self.declared_pose = Some(pose.trim().to_string());
        }
        if let Some(gv) = patch.get("graybox_verified").and_then(|v| v.as_bool()) {
            self.workflow.graybox_verified = gv;
        }
        if let Some(dims) = patch
            .get("recommended_dims_whd")
            .and_then(|v| v.as_array())
            .filter(|a| a.len() == 3)
            && let (Some(w), Some(h), Some(d)) =
                (dims[0].as_i64(), dims[1].as_i64(), dims[2].as_i64())
        {
            self.recommended_dims_whd = Some([w as i32, h as i32, d as i32]);
        }
        self.refresh_hash();
        Ok(())
    }

    pub fn record_diff_check(&mut self, world_rev: u64, iou_pct: Option<f32>) {
        self.workflow.diff_checked = true;
        self.workflow.diff_check_count = self.workflow.diff_check_count.saturating_add(1);
        self.workflow.last_diff_revision = Some(world_rev);
        if let Some(iou) = iou_pct {
            self.workflow.last_diff_iou_pct = Some(iou);
        }
        if !self.workflow.graybox_verified {
            self.workflow.graybox_verified = true;
            self.workflow.graybox_revision = Some(world_rev);
        }
        self.updated_at = now_unix();
    }

    pub fn missing_required_fields(&self) -> Vec<&'static str> {
        let mut missing = Vec::new();
        if self.bays.is_none_or(|b| b == 0) {
            missing.push("bays");
        }
        let datum_ok = self
            .datum
            .as_ref()
            .is_some_and(|d| d.y_ridge > d.y_ground && d.y_eave >= d.y_ground);
        if !datum_ok {
            missing.push("datum");
        }
        let pitch_ok = self.pitch.as_ref().is_some_and(|p| {
            p.roof_pitch_deg.is_finite() && (0.0..=89.0).contains(&p.roof_pitch_deg)
        });
        if !pitch_ok {
            missing.push("pitch");
        }
        missing
    }
}

/// Canonical on-disk project path: `projects/<world_id>/refspec.json`.
pub fn refspec_disk_path(projects_dir: &Path, world_id: &str) -> PathBuf {
    projects_dir
        .join(sanitize_world_id(world_id))
        .join("refspec.json")
}

/// Atomically persist `refspec.json` inside `projects/<world_id>/refspec.json`.
pub fn save_refspec_to_project(
    projects_dir: &Path,
    world_id: &str,
    spec: &RefSpec,
) -> Result<PathBuf, String> {
    let path = refspec_disk_path(projects_dir, world_id);
    let body = serde_json::to_string_pretty(spec)
        .map_err(|e| format!("Serialize refspec.json failed: {}", e))?;
    write_file_atomic(&path, body.as_bytes(), false)?;
    Ok(path)
}

/// Load persisted `projects/<world_id>/refspec.json` if present and valid.
pub fn load_refspec_from_project(projects_dir: &Path, world_id: &str) -> Option<RefSpec> {
    let path = refspec_disk_path(projects_dir, world_id);
    let raw = fs::read_to_string(&path).ok()?;
    let mut spec: RefSpec = serde_json::from_str(&raw).ok()?;
    if spec.refspec_sha256.trim().is_empty() {
        spec.refspec_sha256 = spec.compute_hash();
    }
    Some(spec)
}

// ============================================================================
// Built Facade Bay Counter + Executable RefSpec Contract Audit
// ============================================================================

#[derive(Debug, Clone)]
pub struct BuiltBayMeasurement {
    pub primary_face: &'static str,
    pub measured_bays: usize,
    pub pier_bays: usize,
    pub opening_bays: usize,
    pub primary_span: i32,
}

fn is_post_or_pier_block(bn: &str, shape: BlockShape) -> bool {
    matches!(shape, BlockShape::FencePost | BlockShape::WallPost)
        || bn.ends_with("_log")
        || bn.ends_with("_wood")
        || bn.ends_with("_stem")
        || bn.ends_with("_hyphae")
        || bn.ends_with("_pillar")
        || bn.contains("pillar")
        || bn.contains("column")
        || bn.contains("bamboo_block")
}

fn is_facade_opening_voxel(world: &World, id: u16) -> bool {
    if id == 0 {
        return true;
    }
    let vis = world.palette.vis(id);
    let bn = vis.base_name.as_str();
    bn.contains("glass")
        || bn.contains("bars")
        || bn.contains("door")
        || bn.contains("trapdoor")
        || bn.contains("fence")
        || bn.contains("gate")
        || bn.contains("lantern")
        || bn.contains("chain")
        || !vis.is_full_cube
        || vis.transparent
}

fn count_merged_runs(positions: &[i32], max_gap: i32) -> usize {
    if positions.is_empty() {
        return 0;
    }
    let mut runs = 1usize;
    let mut prev = positions[0];
    for &p in &positions[1..] {
        if p - prev > max_gap {
            runs += 1;
        }
        prev = p;
    }
    runs
}

/// Measure horizontal structural bay count along a building's primary exterior facade by combining:
/// 1. Structural vertical column/pier rhythm (logs, pillars, walls, protruding pilasters, or contrasting vertical strips)
/// 2. Recessed window/arch opening rhythm along the mid-facade wall band.
pub fn measure_built_facade_bays(
    world: &World,
    eff_bounds: [i32; 6],
    ground_y: i32,
) -> BuiltBayMeasurement {
    let [x0, y0, z0, x1, y1, z1] = eff_bounds;
    let span_x = (x1 - x0 + 1).max(1);
    let span_y = (y1 - y0 + 1).max(1);
    let span_z = (z1 - z0 + 1).max(1);

    let wy0 = y0.max(ground_y + 1).min(y1);
    let wy1 = (y0 + ((span_y * 56) / 100).max(3)).min(y1);
    let wall_h = (wy1 - wy0 + 1).max(1);

    // Evaluate each of the 4 cardinal facade strips (depth up to 3 blocks inward from outer shell)
    #[derive(Clone, Copy)]
    struct FaceSpec {
        name: &'static str,
        along_x: bool,
        u0: i32,
        u1: i32,
        v_outer: i32,
        v_step: i32,
        span: i32,
    }
    let faces = [
        FaceSpec {
            name: "south_+z",
            along_x: true,
            u0: x0,
            u1: x1,
            v_outer: z1,
            v_step: -1,
            span: span_x,
        },
        FaceSpec {
            name: "north_-z",
            along_x: true,
            u0: x0,
            u1: x1,
            v_outer: z0,
            v_step: 1,
            span: span_x,
        },
        FaceSpec {
            name: "east_+x",
            along_x: false,
            u0: z0,
            u1: z1,
            v_outer: x1,
            v_step: -1,
            span: span_z,
        },
        FaceSpec {
            name: "west_-x",
            along_x: false,
            u0: z0,
            u1: z1,
            v_outer: x0,
            v_step: 1,
            span: span_z,
        },
    ];

    let max_span = span_x.max(span_z);
    let mut best = BuiltBayMeasurement {
        primary_face: "south_+z",
        measured_bays: 0,
        pier_bays: 0,
        opening_bays: 0,
        primary_span: max_span,
    };

    for f in faces {
        // Focus on primary facade axis (>= 65% of longest horizontal dimension)
        if f.span * 100 < max_span * 65 {
            continue;
        }
        let max_depth = (if f.along_x { span_z } else { span_x }).min(4);
        if f.span < 5 || max_depth < 1 {
            continue;
        }

        // 1. Find the dominant outer wall plane depth `wall_d` for this facade
        let mut depth_solid_counts = vec![0usize; max_depth as usize];
        let mut mat_counts: HashMap<String, usize> = HashMap::new();
        for d in 0..max_depth {
            let v = f.v_outer + d * f.v_step;
            for u in f.u0..=f.u1 {
                for y in wy0..=wy1 {
                    let (x, z) = if f.along_x { (u, v) } else { (v, u) };
                    let id = world.get_id(x, y, z);
                    if is_arch_voxel(world, x, y, z, id, ground_y) {
                        depth_solid_counts[d as usize] += 1;
                        if d <= 2 {
                            *mat_counts
                                .entry(world.palette.vis(id).base_name.clone())
                                .or_insert(0) += 1;
                        }
                    }
                }
            }
        }
        let wall_d = depth_solid_counts
            .iter()
            .enumerate()
            .max_by_key(|&(_, &cnt)| cnt)
            .map(|(d, _)| d as i32)
            .unwrap_or(0);
        if depth_solid_counts[wall_d as usize] < (f.span as usize).max(4) {
            continue;
        }
        let dom_mat = mat_counts
            .iter()
            .max_by_key(|&(_, &c)| c)
            .map(|(k, _)| k.as_str())
            .unwrap_or("");

        // 2. Scan horizontal positions `u` for vertical structural piers & window openings
        let mut pier_us: Vec<i32> = Vec::new();
        let mut opening_us: Vec<i32> = Vec::new();
        let min_pier_h = ((wall_h * 55) / 100).max(2);
        let win_y0 = (wy0 + 1).min(wy1);
        let win_y1 = (wy1 - 1).max(win_y0);

        for u in f.u0..=f.u1 {
            let mut post_hits = 0i32;
            let mut proud_hits = 0i32;
            let mut contrast_hits = 0i32;
            let mut opening_hits = 0i32;
            let mut solid_on_wall = 0i32;

            for y in wy0..=wy1 {
                // Check outer-to-wall_d slice for vertical post or proud pilaster
                let mut col_post = false;
                let mut col_proud = false;
                let mut col_contrast = false;
                for d in 0..=wall_d {
                    let v = f.v_outer + d * f.v_step;
                    let (x, z) = if f.along_x { (u, v) } else { (v, u) };
                    let id = world.get_id(x, y, z);
                    if !is_arch_voxel(world, x, y, z, id, ground_y) {
                        continue;
                    }
                    let vis = world.palette.vis(id);
                    if is_post_or_pier_block(&vis.base_name, vis.shape) {
                        col_post = true;
                    }
                    let is_solid_cube = vis.is_full_cube && !vis.transparent;
                    if d < wall_d && is_solid_cube {
                        col_proud = true;
                    }
                    if d == wall_d
                        && is_solid_cube
                        && !dom_mat.is_empty()
                        && vis.base_name != dom_mat
                    {
                        col_contrast = true;
                    }
                }
                if col_post {
                    post_hits += 1;
                }
                if col_proud {
                    proud_hits += 1;
                }
                if col_contrast {
                    contrast_hits += 1;
                }

                // Check wall_d plane for solid vs mid-band recessed window/arch opening
                let v_wall = f.v_outer + wall_d * f.v_step;
                let (wx, wz) = if f.along_x { (u, v_wall) } else { (v_wall, u) };
                let wid = world.get_id(wx, y, wz);
                let wvis = world.palette.vis(wid);
                if is_arch_voxel(world, wx, y, wz, wid, ground_y)
                    && wvis.is_full_cube
                    && !wvis.transparent
                {
                    solid_on_wall += 1;
                } else if (win_y0..=win_y1).contains(&y) && is_facade_opening_voxel(world, wid) {
                    // Only count an opening if the facade actually has wall/header context at this u
                    // (e.g., solid block above or below along y) so empty air outside a narrow wing isn't counted!
                    let v_below = world.get_id(wx, wy0, wz);
                    let v_above = world.get_id(wx, wy1, wz);
                    if v_below != 0 || v_above != 0 {
                        opening_hits += 1;
                    }
                }
            }

            if post_hits >= min_pier_h || proud_hits >= min_pier_h || contrast_hits >= min_pier_h {
                pier_us.push(u);
            }
            if opening_hits >= 1 && solid_on_wall < wall_h {
                opening_us.push(u);
            }
        }

        let pier_count = count_merged_runs(&pier_us, 1);
        let pier_bays = pier_count.saturating_sub(1);
        let opening_bays = count_merged_runs(&opening_us, 1);
        let measured = if pier_bays >= 1 {
            pier_bays.max(opening_bays)
        } else {
            opening_bays
        };
        if measured > best.measured_bays
            || (measured == best.measured_bays && pier_bays > best.pier_bays)
        {
            best = BuiltBayMeasurement {
                primary_face: f.name,
                measured_bays: measured,
                pier_bays,
                opening_bays,
                primary_span: f.span,
            };
        }
    }

    best
}

#[derive(Debug, Clone)]
pub struct RefSpecAuditOutcome {
    pub report_json: Value,
    pub defects: Vec<Value>,
    pub action_hints: Vec<String>,
}

/// Enforce the persisted `RefSpec` contract inside `audit_craft`.
/// Any missing required spec field (`bays`/`datum`/`pitch`), structural bay/datum/pitch mismatch,
/// or skipped visual diff (`compare_image` / `multiview_diff`) emits blocking defects (`verdict != PASS`).
pub fn evaluate_refspec_contract(
    world: &World,
    eff_bounds: [i32; 6],
    ground_y: i32,
    arch_total: usize,
    roof: &RoofSilhouetteReport,
    _rhythm: &RhythmSymmetryReport,
    spec: &RefSpec,
) -> RefSpecAuditOutcome {
    let mut defects: Vec<Value> = Vec::new();
    let mut action_hints: Vec<String> = Vec::new();

    let missing = spec.missing_required_fields();
    let spec_complete = missing.is_empty();
    if !spec_complete {
        let msg = format!(
            "World declares reference spec (`refspec_sha256={}`) but is missing required measurements: {:?}. Record `bays`, `datum`, and `pitch` via `analyze_ref` or `ouranix_inspect_region(mode='set_refspec', ...)`.",
            &spec.refspec_sha256[..spec.refspec_sha256.len().min(12)],
            missing
        );
        defects.push(json!({
            "code": "REFSPEC_INCOMPLETE",
            "severity": "fail",
            "blocking": true,
            "missing_fields": missing,
            "refspec_sha256": spec.refspec_sha256,
            "message": msg
        }));
        action_hints.push(format!(
            "Run `ouranix_capture_camera(preset='analyze_ref', reference_image='...')` or `ouranix_inspect_region(mode='set_refspec', ...)` to record missing refspec fields {:?}.",
            missing
        ));
    }

    let bays_meas = measure_built_facade_bays(world, eff_bounds, ground_y);
    let actual_y_ground = ground_y;
    let actual_y_ridge = eff_bounds[4];
    let actual_y_eave = if roof.roof_cols >= 8 && roof.eave_y.is_finite() {
        roof.eave_y.round() as i32
    } else {
        ground_y + ((actual_y_ridge - ground_y) * 6 / 10).max(1)
    };
    let actual_pitch_deg = if roof.roof_cols >= 8 && roof.mean_pitch_deg.is_finite() {
        (roof.mean_pitch_deg * 10.0).round() / 10.0
    } else {
        0.0
    };

    let mut bays_match = true;
    let mut datum_match = true;
    let mut pitch_match = true;
    let mut diff_checked = spec.workflow.diff_checked;

    if arch_total >= 40 {
        // 1. Bay count contract
        if let Some(exp_bays) = spec.bays
            && exp_bays >= 1
        {
            let diff = (bays_meas.measured_bays as i32 - exp_bays as i32).abs();
            let tol = if exp_bays <= 2 { 0 } else { 1 };
            bays_match = bays_meas.measured_bays > 0 && diff <= tol;
            if !bays_match {
                let msg = format!(
                    "Built primary facade ('{}') measures {} bay(s) (pier_bays={}, opening_bays={}), conflicting with declared refspec bays={} (tolerance ±{}).",
                    bays_meas.primary_face,
                    bays_meas.measured_bays,
                    bays_meas.pier_bays,
                    bays_meas.opening_bays,
                    exp_bays,
                    tol
                );
                defects.push(json!({
                    "code": "REFSPEC_BAYS_MISMATCH",
                    "severity": "fail",
                    "blocking": true,
                    "expected_bays": exp_bays,
                    "measured_bays": bays_meas.measured_bays,
                    "primary_face": bays_meas.primary_face,
                    "message": msg
                }));
                action_hints.push(format!(
                    "Align primary facade structural columns/openings to match refspec bays={} (currently measured {}).",
                    exp_bays, bays_meas.measured_bays
                ));
            }
        }

        // 2. Datum (total height & eave-to-ridge ratio) contract
        if let Some(ref d) = spec.datum
            && d.y_ridge > d.y_ground
        {
            let spec_h = (d.y_ridge - d.y_ground).max(1) as f64;
            let actual_h = (actual_y_ridge - actual_y_ground).max(1) as f64;
            let h_ratio = actual_h / spec_h;
            let spec_eave_frac = ((d.y_eave - d.y_ground) as f64 / spec_h).clamp(0.0, 1.0);
            let actual_eave_frac =
                ((actual_y_eave - actual_y_ground) as f64 / actual_h).clamp(0.0, 1.0);
            let eave_err = (actual_eave_frac - spec_eave_frac).abs();
            datum_match = (0.45..=2.25).contains(&h_ratio) && eave_err <= 0.28;
            if !datum_match {
                let msg = format!(
                    "Built vertical datum (ground={}, eave={}, ridge={}, H={:.0}) deviates from refspec datum (ground={}, eave={}, ridge={}, H={:.0}; height_ratio={:.2}, eave_frac_err={:.2}).",
                    actual_y_ground,
                    actual_y_eave,
                    actual_y_ridge,
                    actual_h,
                    d.y_ground,
                    d.y_eave,
                    d.y_ridge,
                    spec_h,
                    h_ratio,
                    eave_err
                );
                defects.push(json!({
                    "code": "REFSPEC_DATUM_MISMATCH",
                    "severity": "fail",
                    "blocking": true,
                    "expected_datum": d,
                    "measured_datum": {
                        "y_ground": actual_y_ground,
                        "y_eave": actual_y_eave,
                        "y_ridge": actual_y_ridge,
                    },
                    "message": msg
                }));
                action_hints.push(format!(
                    "Adjust wall/eave/ridge elevations to match refspec datum (expected eave_frac={:.2}, total_H≈{:.0}).",
                    spec_eave_frac, spec_h
                ));
            }
        }

        // 3. Roof pitch angle contract
        if let Some(ref p) = spec.pitch
            && p.roof_pitch_deg.is_finite()
        {
            let exp_deg = p.roof_pitch_deg as f64;
            let err_deg = (actual_pitch_deg - exp_deg).abs();
            let flat_conflict = (exp_deg >= 25.0 && actual_pitch_deg < 8.0)
                || (exp_deg < 12.0 && actual_pitch_deg > 30.0);
            pitch_match = !flat_conflict && err_deg <= 20.0;
            if !pitch_match {
                let msg = format!(
                    "Built roof pitch ({:.1} deg, profile='{}') deviates from declared refspec pitch ({:.1} deg, recipe={:?}).",
                    actual_pitch_deg, roof.detected_profile, exp_deg, p.step_recipe
                );
                defects.push(json!({
                    "code": "REFSPEC_PITCH_MISMATCH",
                    "severity": "fail",
                    "blocking": true,
                    "expected_pitch_deg": exp_deg,
                    "measured_pitch_deg": actual_pitch_deg,
                    "message": msg
                }));
                action_hints.push(format!(
                    "Match roof stair/slab slope to refspec pitch ~{:.0} deg (currently {:.1} deg).",
                    exp_deg, actual_pitch_deg
                ));
            }
        }

        // 4. Workflow visual diff contract (cannot skip reference diff!)
        if !spec.workflow.diff_checked {
            diff_checked = false;
            let msg = format!(
                "Reference-guided build (`refspec_sha256={}`) skipped visual diff verification. Run `ouranix_capture_camera(compare_image='...', diff_mode='semantic_edges')` or `preset='multiview_diff'` before final audit.",
                &spec.refspec_sha256[..spec.refspec_sha256.len().min(12)]
            );
            defects.push(json!({
                "code": "REFSPEC_DIFF_SKIPPED",
                "severity": "fail",
                "blocking": true,
                "refspec_sha256": spec.refspec_sha256,
                "message": msg
            }));
            action_hints.push(
                "Run `ouranix_capture_camera` with `compare_image` (or `preset='multiview_diff'`) to verify graybox/detail alignment against the reference photo.".to_string(),
            );
        } else if let Some(last_rev) = spec.workflow.last_diff_revision
            && world.revision > last_rev.saturating_add(4)
        {
            defects.push(json!({
                "code": "REFSPEC_DIFF_STALE",
                "severity": "advisory",
                "blocking": false,
                "last_diff_revision": last_rev,
                "current_revision": world.revision,
                "message": format!(
                    "Last reference visual diff ran at revision {} (current revision {}). Re-run `compare_image` / `multiview_diff` to confirm recent edits.",
                    last_rev, world.revision
                )
            }));
        }
    }

    let passed = defects
        .iter()
        .all(|d| !d.get("blocking").and_then(|v| v.as_bool()).unwrap_or(true));

    let report_json = json!({
        "schema": spec.schema,
        "refspec_sha256": spec.refspec_sha256,
        "sources_count": spec.sources.len(),
        "complete": spec_complete,
        "missing_fields": missing,
        "expected": {
            "bays": spec.bays,
            "datum": spec.datum,
            "pitch_deg": spec.pitch.as_ref().map(|p| p.roof_pitch_deg),
            "pitch_recipe": spec.pitch.as_ref().and_then(|p| p.step_recipe.clone()),
        },
        "measured": {
            "primary_face": bays_meas.primary_face,
            "bays": bays_meas.measured_bays,
            "pier_bays": bays_meas.pier_bays,
            "opening_bays": bays_meas.opening_bays,
            "y_ground": actual_y_ground,
            "y_eave": actual_y_eave,
            "y_ridge": actual_y_ridge,
            "pitch_deg": actual_pitch_deg,
        },
        "checks": {
            "spec_complete": spec_complete,
            "bays_match": bays_match,
            "datum_match": datum_match,
            "pitch_match": pitch_match,
            "diff_checked": diff_checked,
        },
        "workflow": spec.workflow,
        "passed": passed,
    });

    RefSpecAuditOutcome {
        report_json,
        defects,
        action_hints,
    }
}
