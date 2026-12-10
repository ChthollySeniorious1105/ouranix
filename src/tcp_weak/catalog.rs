use super::*;

pub(super) fn fnv1a_64(bytes: &[u8]) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{:016x}", h)
}

pub(super) fn build_catalog(family: Option<&str>) -> Value {
    let families = vec![
        (
            "session",
            "TCP connection status, spatial part ledger, marks & pipelines",
            vec![
                ("ping", "{}"),
                ("status", "{}"),
                ("catalog", "{\"family\":\"structure\"}"),
                ("parts", "{}"),
                ("measure_parts", "{}"),
                ("audit_see", "{\"mode\":\"vanilla\",\"preset\":\"hero_3q\"}"),
                (
                    "pipe",
                    "{\"steps\":[{\"op\":\"build_structure\",\"part_id\":\"hall\",\"args\":{...}},{\"op\":\"build_structure\",\"part_id\":\"roof\",\"args\":{\"y\":\"@hall.roof_y\",...}}]}",
                ),
                ("txn_mark", "{\"label\":\"before_roof\"}"),
                ("txn_revert", "{\"label\":\"before_roof\"}"),
            ],
        ),
        (
            "world",
            "Create, switch, save, load, undo/redo or inspect worlds",
            vec![
                (
                    "new_world",
                    "{\"name\":\"my_build\",\"mc_version\":\"1.21.11\"}",
                ),
                ("world_info", "{}"),
                ("list_worlds", "{}"),
                ("save_world", "{}"),
                ("load_world", "{\"world_id\":\"...\"}"),
                ("undo", "{\"steps\":1}"),
                ("redo", "{\"steps\":1}"),
            ],
        ),
        (
            "blocks",
            "Discover real vanilla/mod block IDs & visual affordances (NEVER guess block IDs)",
            vec![
                (
                    "list_mod_blocks",
                    "{\"query\":\"roof tile dark\",\"limit\":24}",
                ),
                ("list_mods", "{}"),
                ("set_mc_version", "{\"mc_version\":\"1.21.11\"}"),
            ],
        ),
        (
            "terrain",
            "Sculpt natural hills/plazas, erode, query surface height, survey terrain",
            vec![
                (
                    "sculpt_terrain",
                    "{\"cx\":0,\"cz\":0,\"rx\":48,\"rz\":48,\"profile\":\"hill\",\"base_y\":64,\"center_plaza_r\":24,\"center_plaza_y\":64}",
                ),
                ("erode_terrain", "{\"iterations\":3}"),
                (
                    "terrain_brush",
                    "{\"mode\":\"smooth\",\"x\":0,\"y\":64,\"z\":0,\"radius\":6}",
                ),
                ("query_surface", "{\"x\":0,\"z\":0}"),
                ("survey_map", "{\"cx\":0,\"cz\":0,\"radius\":64}"),
                (
                    "set_biome",
                    "{\"x0\":-32,\"z0\":-32,\"x1\":32,\"z1\":32,\"biome\":\"minecraft:plains\"}",
                ),
            ],
        ),
        (
            "structure",
            "Primary 3D architectural compiler (Weak Mode enables high relief & material-neutral derivation)",
            vec![
                (
                    "build_structure",
                    "{\"kind\":\"hall_box|cyl_tower|courtyard_wall|plinth|colonnade|arch_bridge|staircase|chimney|cga_facade|macro_massing|urban_parcel_fabric|site_grounding\",\"cx\":0,\"y\":64,\"cz\":0,...}",
                ),
                (
                    "build_rotated",
                    "{\"cx\":0,\"y\":64,\"cz\":0,\"w\":12,\"h\":8,\"d\":10,\"yaw\":30,...}",
                ),
                ("build_blueprint", "{\"ops\":[...]}"),
                (
                    "fill_box",
                    "{\"x0\":0,\"y0\":64,\"z0\":0,\"x1\":4,\"y1\":64,\"z1\":4,\"block\":\"...\"}",
                ),
                (
                    "set_blocks",
                    "{\"blocks\":[{\"x\":0,\"y\":64,\"z\":0,\"block\":\"...\"}]}",
                ),
            ],
        ),
        (
            "roof",
            "Curved roofs, multi-wing valleys, vaults/tracery, spires, gables, hips, domes, trusses",
            vec![(
                "build_structure",
                "{\"kind\":\"parametric_roof|multi_wing_roof|east_asian_roof|parametric_vault|roof_spire|roof_dome|roof_gable|roof_hip|roof_truss\",\"cx\":0,\"y\":\"@hall.roof_y\",\"cz\":0,...}",
            )],
        ),
        (
            "interior",
            "Walkable multi-story interiors, staircases & lived-in furnishing",
            vec![
                (
                    "build_structure",
                    "{\"kind\":\"interior_structure\",\"bounds\":[x0,y0,z0,x1,y1,z1],\"furnish\":true,\"room_type\":\"auto\"}",
                ),
                (
                    "set_block_entity",
                    "{\"x\":0,\"y\":65,\"z\":0,\"kind\":\"sign|banner|chest\",\"lines\":[...]}",
                ),
            ],
        ),
        (
            "landscape",
            "Custom botanical trees, rocks, waterfalls, sinuous streams, winding paths, bridges & edge-softening",
            vec![
                (
                    "sculpt_stream",
                    "{\"points\":[[-18,12],[-4,16],[10,8],[22,14]],\"width\":3.5,\"depth\":2,\"flora_blocks\":[\"sugar_cane\",\"lily_pad\",\"fern\"]}",
                ),
                (
                    "soften_edges",
                    "{\"foliage\":[\"oak_leaves[persistent=true]\",\"moss_carpet\",\"fern\"],\"accents\":[\"lantern\"],\"density\":0.45}",
                ),
                (
                    "build_structure",
                    "{\"kind\":\"tree|garden_rock|waterfall|garden_path|garden_bridge\",\"x\":0,\"y\":64,\"z\":0,...}",
                ),
                (
                    "scatter_forest",
                    "{\"cx\":0,\"cz\":0,\"radius\":40,\"count\":12}",
                ),
                (
                    "sculpt_curve",
                    "{\"points\":[[0,64,0],[12,68,12]],\"radius\":2,\"block\":\"...\"}",
                ),
            ],
        ),
        (
            "weathering",
            "CIELAB palette harmony solver & natural weathering/AO gradients (ZERO hardcoded palettes)",
            vec![
                (
                    "palette_harmony",
                    "{\"anchor\":\"#9C6B4E\",\"harmony\":\"analogous|complementary_muted|split_complementary|earth_tonal\",\"contrast\":\"balanced\",\"roof_tone\":\"darker\"}",
                ),
                (
                    "replace_blocks",
                    "{\"bounds\":[x0,y0,z0,x1,y1,z1],\"from\":\"...\",\"to_palette\":[\"...\",\"...\",\"...\"],\"gradient_mode\":\"baked_ao|macro_tripartite|vertical\",\"only_exposed\":true,\"exclude_gravity\":true}",
                ),
            ],
        ),
        (
            "sculpt",
            "Programmable Rhai voxel expressions & sky islands",
            vec![
                (
                    "eval_sculpt",
                    "{\"bounds\":[-16,64,-16,16,96,16],\"script\":\"...\"}",
                ),
                (
                    "sky_island",
                    "{\"cx\":0,\"y\":90,\"cz\":0,\"rx\":24,\"rz\":24}",
                ),
            ],
        ),
        (
            "detail",
            "Multi-civilization micro-details, invariant study & copy/paste templates",
            vec![(
                "template",
                "{\"action\":\"search_details|place_detail|study_cluster|copy|paste|list\",\"query\":\"...\"}",
            )],
        ),
        (
            "audit",
            "Deterministic craft verification, auto-sealing & safe auto-repair",
            vec![
                ("auto_repair", "{\"dry_run\":false,\"max_float_size\":4}"),
                (
                    "resolve_world",
                    "{\"auto_seal_roof\":true,\"auto_seal_seams\":true}",
                ),
                (
                    "inspect_region",
                    "{\"mode\":\"audit_craft|audit_floating|audit_enclosure|audit_interior|palette_stats|text_audit|blocks\"}",
                ),
                ("measure_parts", "{}"),
            ],
        ),
        (
            "camera",
            "Low-token preview renders (vanilla/cinematic/parts_color) & full camera studio",
            vec![
                (
                    "see",
                    "{\"mode\":\"vanilla|cinematic|parts_color\",\"preset\":\"hero_3q|eye_level|hero_low|turnaround|top_down\",\"width\":560,\"height\":315}",
                ),
                (
                    "capture_camera",
                    "{\"preset\":\"turnaround|hero_3q\",\"quality\":\"vanilla|cinematic\",\"width\":960,\"height\":540}",
                ),
                ("focus_viewport", "{\"x\":0,\"y\":70,\"z\":0}"),
            ],
        ),
        (
            "export",
            "Gated world / Litematica / Schem / GLB / Blueprint / BOM exports (requires audit_craft PASS)",
            vec![
                (
                    "export_world",
                    "{\"name\":\"my_build\",\"format\":\"world|glb|html|blueprint_html|datapack|bom_md\"}",
                ),
                ("export_litematic", "{\"name\":\"my_build\"}"),
                ("export_schem", "{\"name\":\"my_build\"}"),
            ],
        ),
    ];

    if let Some(fam) = family
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
    {
        for (name, desc, ops) in &families {
            if *name == fam || name.contains(&fam) {
                let items: Vec<Value> = ops
                    .iter()
                    .map(|(o, sk)| json!({"op": o, "skeleton": sk}))
                    .collect();
                return json!({
                    "family": name,
                    "description": desc,
                    "ops": items,
                    "tip": "Any of the 49 Ouranix tools also works directly by canonical name with or without `ouranix_` prefix."
                });
            }
        }
    }

    let summary: Vec<Value> = families
        .iter()
        .map(|(name, desc, ops)| {
            let op_names: Vec<&str> = ops.iter().map(|(o, _)| *o).collect();
            json!({ "family": name, "when": desc, "ops": op_names })
        })
        .collect();
    json!({
        "families": summary,
        "total_engine_tools": 49,
        "tcp_super_ops": ["ping", "status", "catalog", "palette_harmony", "sculpt_stream", "soften_edges", "parts", "measure_parts", "pipe", "see", "audit", "audit_see", "auto_repair", "txn_mark", "txn_revert"],
        "tip": "Call `{\"op\":\"catalog\",\"args\":{\"family\":\"structure\"}}` for exact skeletons."
    })
}

pub(super) fn suggest_tcp_op(raw_op: &str) -> Option<String> {
    let q = raw_op.trim().to_ascii_lowercase();
    let q_clean = q.strip_prefix("ouranix_").unwrap_or(&q);
    let mut candidates: Vec<String> = vec![
        "ping",
        "status",
        "catalog",
        "palette_harmony",
        "sculpt_stream",
        "soften_edges",
        "parts",
        "measure_parts",
        "pipe",
        "see",
        "audit",
        "audit_see",
        "auto_repair",
        "txn_mark",
        "txn_revert",
    ]
    .into_iter()
    .map(|s| s.to_string())
    .collect();
    if let Some(arr) = tools_manifest().as_array() {
        for t in arr {
            if let Some(name) = t.get("name").and_then(|v| v.as_str()) {
                candidates.push(name.strip_prefix("ouranix_").unwrap_or(name).to_string());
            }
        }
    }
    let mut best: Option<(usize, String)> = None;
    for cand in candidates {
        let d = simple_edit_distance(q_clean, &cand);
        if best.as_ref().is_none_or(|(bd, _)| d < *bd) {
            best = Some((d, cand));
        }
    }
    best.filter(|(d, c)| *d <= (c.len() / 2).max(3))
        .map(|(_, c)| c)
}

pub(super) fn simple_edit_distance(a: &str, b: &str) -> usize {
    let ab: Vec<char> = a.chars().collect();
    let bb: Vec<char> = b.chars().collect();
    let (m, n) = (ab.len(), bb.len());
    let mut prev: Vec<usize> = (0..=n).collect();
    let mut curr = vec![0usize; n + 1];
    for i in 1..=m {
        curr[0] = i;
        for j in 1..=n {
            let cost = if ab[i - 1] == bb[j - 1] { 0 } else { 1 };
            curr[j] = (prev[j] + 1).min(curr[j - 1] + 1).min(prev[j - 1] + cost);
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    prev[n]
}

pub(super) fn canonicalize_tool_name(raw_op: &str) -> Option<String> {
    let trimmed = raw_op.trim();
    if trimmed.is_empty() {
        return None;
    }
    let with_prefix = if trimmed.starts_with("ouranix_") {
        trimmed.to_string()
    } else {
        format!("ouranix_{}", trimmed)
    };
    if let Some(arr) = tools_manifest().as_array()
        && arr
            .iter()
            .any(|t| t.get("name").and_then(|v| v.as_str()) == Some(with_prefix.as_str()))
    {
        return Some(with_prefix);
    }
    None
}

pub(super) fn is_write_tool(tool: &str) -> bool {
    matches!(
        tool,
        "ouranix_sculpt_terrain"
            | "ouranix_erode_terrain"
            | "ouranix_terrain_brush"
            | "ouranix_sculpt_curve"
            | "ouranix_build_rotated"
            | "ouranix_template"
            | "ouranix_eval_sculpt"
            | "ouranix_sky_island"
            | "ouranix_fill_box"
            | "ouranix_set_blocks"
            | "ouranix_build_structure"
            | "ouranix_build_blueprint"
            | "ouranix_scatter_forest"
            | "ouranix_replace_blocks"
            | "ouranix_build_mapart"
    )
}

pub(crate) struct TcpSeeReq<'a> {
    pub(crate) mode: &'a str,
    pub(crate) preset: &'a str,
    pub(crate) size: [u32; 2],
    pub(crate) force: bool,
}

/// Render a fast low-token preview PNG (vanilla | cinematic | parts_color) straight to `exports/`
/// from an ALREADY-CAPTURED `World` snapshot so `audit + see` never drift across worlds or revisions!
pub(crate) fn render_tcp_see_from_snapshot(
    state: &Arc<AppState>,
    wf_id: &str,
    world: &crate::world::World,
    parts: &[PartRecord],
    req: TcpSeeReq<'_>,
    last_preview_hash: &mut Option<String>,
) -> Result<Value, String> {
    let TcpSeeReq {
        mode,
        preset,
        size: [width, height],
        force,
    } = req;
    let w_clamped = width.clamp(240, 1280);
    let h_clamped = height.clamp(160, 720);
    let mode_lc = mode.trim().to_ascii_lowercase();
    let is_parts_color = mode_lc == "parts_color";

    let mut legend = Vec::new();
    let png_bytes = if is_parts_color {
        let mut cloned = world.clone_for_studio(false);
        const PALETTE_BLOCKS: [&str; 12] = [
            "red_concrete",
            "blue_concrete",
            "lime_concrete",
            "yellow_concrete",
            "orange_concrete",
            "cyan_concrete",
            "magenta_concrete",
            "purple_concrete",
            "pink_concrete",
            "light_blue_concrete",
            "white_concrete",
            "light_gray_concrete",
        ];
        for (idx, p) in parts.iter().enumerate() {
            let col_name = PALETTE_BLOCKS[idx % PALETTE_BLOCKS.len()];
            let cid = cloned.palette.get_or_insert(col_name);
            let [x0, y0, z0, x1, y1, z1] = p.bounds;
            // Repaint non-air voxels inside this part's bounds (capped at 400k voxels for instant render)
            let vol = ((x1 - x0 + 1).max(0) as i64)
                * ((y1 - y0 + 1).max(0) as i64)
                * ((z1 - z0 + 1).max(0) as i64);
            if vol <= 400_000 {
                for x in x0..=x1 {
                    for y in y0..=y1 {
                        for z in z0..=z1 {
                            if cloned.get_id(x, y, z) != 0 {
                                cloned.set_id(x, y, z, cid);
                            }
                        }
                    }
                }
            }
            legend.push(json!({
                "part_id": p.id,
                "color": col_name,
                "bounds": p.bounds,
            }));
        }
        let preset_lc = preset.trim().to_ascii_lowercase();
        let view_name = match preset_lc.as_str() {
            "isometric" | "iso" | "hero" | "hero_3q" | "" => "front_right",
            other => other,
        };
        let bounds = cloned
            .info()
            .bounds
            .map(|b| [b.min_x, b.min_y, b.min_z, b.max_x, b.max_y, b.max_z])
            .unwrap_or([-16, 60, -16, 16, 80, 16]);
        let aspect = w_clamped as f32 / h_clamped.max(1) as f32;
        let (cam, look_at, fov, max_d) =
            camera_for_named_view(bounds, view_name, "+z", false, 45.0, aspect);
        render_camera_png_ex(
            &cloned,
            &crate::raycast::CameraView::new(
                cam,
                look_at,
                fov,
                [w_clamped, h_clamped],
                max_d,
                "day",
                None,
            ),
            &crate::gpu::RenderSettings::standard(),
            None,
        )
    } else {
        let preset_lc = preset.trim().to_ascii_lowercase();
        let view_name = match preset_lc.as_str() {
            "isometric" | "iso" | "hero" | "hero_3q" | "" => "front_right",
            other => other,
        };
        let settings = if mode_lc == "cinematic" {
            crate::gpu::RenderSettings::cinematic()
        } else if mode_lc == "vanilla" {
            crate::gpu::RenderSettings::vanilla()
        } else {
            crate::gpu::RenderSettings::standard()
        };
        let bounds = world
            .info()
            .bounds
            .map(|b| [b.min_x, b.min_y, b.min_z, b.max_x, b.max_y, b.max_z])
            .unwrap_or([-16, 60, -16, 16, 80, 16]);
        let aspect = w_clamped as f32 / h_clamped.max(1) as f32;
        let (cam, look_at, fov, max_d) =
            camera_for_named_view(bounds, view_name, "+z", false, 45.0, aspect);
        let see_tod = if mode_lc == "cinematic" {
            "sunset"
        } else {
            "day"
        };
        render_camera_png_ex(
            world,
            &crate::raycast::CameraView::new(
                cam,
                look_at,
                fov,
                [w_clamped, h_clamped],
                max_d,
                see_tod,
                None,
            ),
            &settings,
            None,
        )
    };

    let hash = fnv1a_64(&png_bytes);
    let deduped = !force && last_preview_hash.as_deref() == Some(hash.as_str());
    *last_preview_hash = Some(hash.clone());

    let _ = std::fs::create_dir_all(&state.exports_dir);
    let fname = format!("tcp_see_{}_{}_{}.png", wf_id, mode_lc, &hash[..8]);
    let fpath = state.exports_dir.join(&fname);
    if !deduped || !fpath.exists() {
        std::fs::write(&fpath, &png_bytes)
            .map_err(|e| format!("Failed writing preview PNG: {}", e))?;
    }

    let parts_count = world.parts.len().max(parts.len());
    let mut out = json!({
        "world_id": wf_id,
        "world_rev": world.revision,
        "world_uid": world.uid,
        "parts_count": parts_count,
        "snapshot_consistent": true,
        "path": fpath.to_string_lossy(),
        "mode": if is_parts_color { "parts_color" } else if mode_lc == "cinematic" { "cinematic" } else { "vanilla" },
        "preset": preset,
        "resolution": [w_clamped, h_clamped],
        "bytes": png_bytes.len(),
        "hash": &hash[..12],
        "deduped": deduped,
    });
    if is_parts_color {
        out["legend"] = json!(legend);
    }
    Ok(out)
}

/// Render a fast low-token preview PNG (vanilla | cinematic | parts_color) straight to `exports/` with hash dedup!
pub(super) fn render_tcp_see(
    state: &Arc<AppState>,
    wf_id: &str,
    req: TcpSeeReq<'_>,
    last_preview_hash: &mut Option<String>,
) -> Result<Value, String> {
    let wf = state.workflows.get_or_create(Some(wf_id), None);
    let (snap, parts) = {
        let w = wf.world.read();
        let parts = state.tcp_part_ledger.sync_from_world(&wf.id, &w);
        (w.clone_for_studio(false), parts)
    };
    render_tcp_see_from_snapshot(state, &wf.id, &snap, &parts, req, last_preview_hash)
}

/// Pairwise 3D spatial relationship scan across all registered parts (`contact` | `clash` | `gap` + `isolated_parts`).
pub(super) fn run_measure_parts(parts: &[PartRecord], world_min_y: i32) -> Value {
    let mut pairs = Vec::new();
    let mut clash_count = 0usize;
    let mut contact_count = 0usize;
    let mut connected: HashMap<String, usize> = parts.iter().map(|p| (p.id.clone(), 0)).collect();

    for i in 0..parts.len() {
        for j in (i + 1)..parts.len() {
            let a = &parts[i];
            let b = &parts[j];
            let [ax0, ay0, az0, ax1, ay1, az1] = a.bounds;
            let [bx0, by0, bz0, bx1, by1, bz1] = b.bounds;

            let ov_x = (ax1.min(bx1) - ax0.max(bx0) + 1).max(0);
            let ov_y = (ay1.min(by1) - ay0.max(by0) + 1).max(0);
            let ov_z = (az1.min(bz1) - az0.max(bz0) + 1).max(0);

            let gap_x = (ax0.max(bx0) - ax1.min(bx1) - 1).max(0);
            let gap_y = (ay0.max(by0) - ay1.min(by1) - 1).max(0);
            let gap_z = (az0.max(bz0) - az1.min(bz1) - 1).max(0);
            let max_gap = gap_x.max(gap_y).max(gap_z);

            let class = if ov_x > 0 && ov_y > 0 && ov_z > 0 {
                // Terrain grounding and shallow 1-2 block architectural seating/eave overlaps are valid contacts;
                // only deep >= 3x3x3 interpenetration between two non-terrain volumes is flagged as a clash.
                let terrain_pair = a.op.contains("terrain") || b.op.contains("terrain");
                let shallow_seat = ov_x <= 2 || ov_y <= 2 || ov_z <= 2;
                if terrain_pair || shallow_seat {
                    contact_count += 1;
                    *connected.entry(a.id.clone()).or_default() += 1;
                    *connected.entry(b.id.clone()).or_default() += 1;
                    "contact"
                } else {
                    clash_count += 1;
                    *connected.entry(a.id.clone()).or_default() += 1;
                    *connected.entry(b.id.clone()).or_default() += 1;
                    "clash"
                }
            } else if max_gap <= 1 {
                contact_count += 1;
                *connected.entry(a.id.clone()).or_default() += 1;
                *connected.entry(b.id.clone()).or_default() += 1;
                "contact"
            } else {
                "gap"
            };

            if class != "gap" || max_gap <= 8 {
                pairs.push(json!({
                    "a": a.id,
                    "b": b.id,
                    "class": class,
                    "overlap": [ov_x, ov_y, ov_z],
                    "gap": [gap_x, gap_y, gap_z],
                    "max_gap": max_gap,
                }));
            }
        }
    }

    let isolated: Vec<Value> = parts
        .iter()
        .filter(|p| {
            p.op != "sculpt_terrain"
                && connected.get(&p.id).copied().unwrap_or(0) == 0
                && p.bounds[1] > world_min_y + 2
        })
        .map(|p| json!({ "part_id": p.id, "bounds": p.bounds, "base_y": p.bounds[1] }))
        .collect();

    let verdict = if parts.is_empty() {
        "degraded"
    } else if !isolated.is_empty() {
        "fail"
    } else {
        "pass"
    };

    json!({
        "verdict": verdict,
        "parts_count": parts.len(),
        "counts": {
            "contact": contact_count,
            "clash": clash_count,
            "isolated": isolated.len(),
        },
        "isolated_parts": isolated,
        "pairs": pairs.into_iter().take(24).collect::<Vec<_>>(),
    })
}
