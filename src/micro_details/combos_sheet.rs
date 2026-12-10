use super::*;

/// Level-2 Constrained Non-Full-Block Combo Discovery (`discover_combos`)!
/// Strictly restricts search to sculpted / slender non-full detail blocks (~90–120 blocks)
/// under survival gravity anti-collapse + MC version compat + silhouette contrast + CIELAB color harmony constraints!
pub fn discover_constrained_combos(
    idx: &AffordanceIndex,
    mode: &str, // "vertical_stack" | "wall_bracket" | "hanging_pendant"
    color_hint: Option<&str>,
    count: usize,
    seed: u64,
    mc_version: Option<McVersion>,
) -> Vec<MicroDetailRecipe> {
    let target_n = count.clamp(1, 9);
    let m = match mode.trim().to_lowercase().as_str() {
        "wall_bracket" | "wall" => "wall_bracket",
        "hanging_pendant" | "hanging" | "pendant" => "hanging_pendant",
        _ => "vertical_stack",
    };

    let filter_arch = |arches: &[&str], forbid_gravity: bool| -> Vec<&AffordanceEntry> {
        let mut v: Vec<&AffordanceEntry> = idx
            .entries
            .iter()
            .filter(|e| {
                e.is_non_full_detail
                    && arches.contains(&e.shape_archetype.as_str())
                    && (!forbid_gravity || !e.has_gravity)
                    && mc_version.is_none_or(|ver| check_version_compat(&e.id, ver).0)
            })
            .collect();
        if let Some(ch) = color_hint {
            let c: Vec<&AffordanceEntry> = v
                .iter()
                .copied()
                .filter(|e| entry_matches_color_str(e, ch))
                .collect();
            if !c.is_empty() {
                v = c;
            }
        }
        v.sort_by(|a, b| {
            let sa = b.metaphors.len() * 3 + usize::from(b.emissive) * 2;
            let sb = a.metaphors.len() * 3 + usize::from(a.emissive) * 2;
            sa.cmp(&sb).then_with(|| a.id.cmp(&b.id))
        });
        v
    };

    // Item 5: Hard-forbid gravity blocks on ALL wall_bracket & hanging_pendant slots,
    // AND on upper non-floor slots (pool_b / pool_c) of vertical_stack!
    let (pool_a, pool_b, pool_c_opt) = match m {
        "wall_bracket" => (
            filter_arch(
                &["wheel_bracket", "stair_step", "thin_panel", "wall_post"],
                true,
            ),
            filter_arch(
                &["hanging_body", "stand_cluster", "hollow_basin", "thin_rod"],
                true,
            ),
            None,
        ),
        "hanging_pendant" => (
            filter_arch(&["thin_rod", "wall_post"], true),
            filter_arch(
                &[
                    "wheel_bracket",
                    "waisted_pedestal",
                    "grate_pane",
                    "thin_rod",
                ],
                true,
            ),
            Some(filter_arch(
                &["hanging_body", "stand_cluster", "hollow_basin"],
                true,
            )),
        ),
        _ => (
            filter_arch(&["waisted_pedestal", "wall_post", "hollow_basin"], false),
            filter_arch(
                &["wall_post", "thin_rod", "grate_pane", "wheel_bracket"],
                true,
            ),
            Some(filter_arch(
                &[
                    "hanging_body",
                    "wheel_bracket",
                    "stand_cluster",
                    "thin_rod",
                    "hollow_basin",
                ],
                true,
            )),
        ),
    };

    if pool_a.is_empty() || pool_b.is_empty() {
        return Vec::new();
    }

    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let mut st = seed.wrapping_add(0x517C_C1B7_2722_0A95);
    let mut next_r = || -> usize {
        st = st
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (st >> 33) as usize
    };

    let cap_a = pool_a.len().min(28);
    let cap_b = pool_b.len().min(28);
    for _ in 0..(target_n * 30) {
        if out.len() >= target_n {
            break;
        }
        let a = pool_a[next_r() % cap_a];
        let b = pool_b[next_r() % cap_b];
        if a.id == b.id && a.shape_archetype != "wall_post" && a.shape_archetype != "thin_rod" {
            continue;
        }
        // Require silhouette contrast (different shape archetype) AND reasonable CIELAB harmony!
        if a.shape_archetype == b.shape_archetype && m != "vertical_stack" {
            continue;
        }
        let de_ab = lab_dist(a.lab, b.lab);
        if de_ab > 42.0 && !a.emissive && !b.emissive {
            continue;
        }

        let c_opt = pool_c_opt.as_ref().and_then(|pc| {
            if pc.is_empty() {
                None
            } else {
                let cap_c = pc.len().min(24);
                let c = pc[next_r() % cap_c];
                if c.id == b.id { None } else { Some(c) }
            }
        });

        let sig = match c_opt {
            Some(c) => format!("{}+{}+{}", a.id, b.id, c.id),
            None => format!("{}+{}", a.id, b.id),
        };
        if !seen.insert(sig) {
            continue;
        }

        let mut vox: Vec<(i32, i32, i32, String)> = Vec::new();
        let mut names = vec![a.name_zh.clone(), b.name_zh.clone()];
        match m {
            "wall_bracket" => {
                vox.push((0, 1, 0, state_for_slot(a, "wall_bracket")));
                vox.push((0, 0, 0, state_for_slot(b, "hang")));
            }
            "hanging_pendant" => {
                vox.push((0, 2, 0, state_for_slot(a, "hang_rod")));
                vox.push((0, 1, 0, state_for_slot(b, "hang")));
                if let Some(c) = c_opt {
                    vox.push((0, 0, 0, state_for_slot(c, "hang")));
                    names.push(c.name_zh.clone());
                }
            }
            _ => {
                vox.push((0, 0, 0, state_for_slot(a, "base")));
                vox.push((0, 1, 0, state_for_slot(b, "shaft")));
                if let Some(c) = c_opt {
                    vox.push((0, 2, 0, state_for_slot(c, "top")));
                    names.push(c.name_zh.clone());
                }
            }
        }
        let cid = format!("discovered_{}_{}", m, out.len() + 1);
        let refs: Vec<(i32, i32, i32, &str)> = vox
            .iter()
            .map(|(x, y, z, s)| (*x, *y, *z, s.as_str()))
            .collect();
        out.push(make_recipe!(
            &cid,
            &format!("受约束异形组合 #{}: {}", out.len() + 1, names.join(" + ")),
            &format!("Discovered Combo #{} ({})", out.len() + 1, m),
            &format!("discovered/{}", m),
            "micro",
            &[m, "discovered"],
            &format!(
                "非满格异形块物理支撑 + 色调和谐探索组合（{}）：{}",
                m,
                names.join(" + ")
            ),
            &[],
            &refs,
        ));
    }
    out
}

pub(super) fn draw_badge_digit(
    img: &mut ImageBuffer<Rgba<u8>, Vec<u8>>,
    x0: u32,
    y0: u32,
    ch: char,
    scale: u32,
    col: Rgba<u8>,
) {
    let rows: [u8; 7] = match ch {
        '#' => [
            0b01010, 0b11111, 0b01010, 0b01010, 0b11111, 0b01010, 0b00000,
        ],
        '1' => [
            0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
        ],
        '2' => [
            0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111,
        ],
        '3' => [
            0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110,
        ],
        '4' => [
            0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010,
        ],
        '5' => [
            0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110,
        ],
        '6' => [
            0b01110, 0b10000, 0b11110, 0b10001, 0b10001, 0b10001, 0b01110,
        ],
        '7' => [
            0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000,
        ],
        '8' => [
            0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110,
        ],
        '9' => [
            0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00001, 0b01110,
        ],
        _ => [0; 7],
    };
    let (iw, ih) = img.dimensions();
    for (r, bits) in rows.iter().enumerate() {
        for c in 0..5u32 {
            if (bits >> (4 - c)) & 1 != 0 {
                for dy in 0..scale {
                    for dx in 0..scale {
                        let px = x0 + c * scale + dx;
                        let py = y0 + (r as u32) * scale + dy;
                        if px < iw && py < ih {
                            img.put_pixel(px, py, col);
                        }
                    }
                }
            }
        }
    }
}

/// Render up to 9 `MicroDetailRecipe`s onto a crisp numbered Contact Sheet PNG (GPU Vanilla 2x RGSS SSAA + CPU fallback)!
pub fn render_details_contact_sheet(
    recipes: &[MicroDetailRecipe],
    assets_dir: &Path,
    mods: Option<&ModRegistry>,
    palette_remap: &HashMap<String, String>,
) -> Result<(Vec<u8>, Vec<Value>), String> {
    let chosen: Vec<&MicroDetailRecipe> = recipes.iter().take(9).collect();
    if chosen.is_empty() {
        return Err("No micro-detail recipes provided for contact sheet preview".into());
    }
    let cols: u32 = if chosen.len() <= 1 {
        1
    } else if chosen.len() <= 4 {
        2
    } else {
        3
    };
    let rows: u32 = (chosen.len() as u32).div_ceil(cols);
    let cell: u32 = 256;
    let pad: u32 = 8;
    let out_w = cols * cell + (cols + 1) * pad;
    let out_h = rows * cell + (rows + 1) * pad;
    let mut canvas: ImageBuffer<Rgba<u8>, Vec<u8>> =
        ImageBuffer::from_pixel(out_w, out_h, Rgba([18, 22, 30, 255]));
    let mut legend = Vec::new();

    for (i, rec) in chosen.iter().enumerate() {
        let mut staging = World::new(assets_dir);
        if let Some(reg) = mods {
            staging.palette.sync_from_mods(reg);
        }
        // Mount-aware neutral architectural studio stage:
        // - `wall`: neutral backing wall behind back plane (z = size[2]) + camera viewing FRONT (-Z outward!)
        // - `ceiling`: neutral ceiling slab above (y = size[1]) so hanging chains/lanterns clearly suspend from ceiling
        // - `floor`: subtle 1-layer stone pedestal under footprint (y = -1)
        let pad_xz = 1;
        match rec.mount.as_str() {
            "wall" => {
                let wall_id = staging.palette.get_or_insert("smooth_stone");
                let back_z = rec.size[2];
                for wx in -pad_xz..=(rec.size[0] - 1 + pad_xz) {
                    for wy in -1..=(rec.size[1]) {
                        staging.set_id(wx, wy, back_z, wall_id);
                    }
                }
            }
            "ceiling" => {
                let ceil_id = staging
                    .palette
                    .get_or_insert("smooth_stone_slab[type=bottom]");
                let top_y = rec.size[1];
                for fx in -pad_xz..=(rec.size[0] - 1 + pad_xz) {
                    for fz in -pad_xz..=(rec.size[2] - 1 + pad_xz) {
                        staging.set_id(fx, top_y, fz, ceil_id);
                    }
                }
            }
            _ => {
                let floor_id = staging.palette.get_or_insert("smooth_stone_slab[type=top]");
                for fx in -pad_xz..=(rec.size[0] - 1 + pad_xz) {
                    for fz in -pad_xz..=(rec.size[2] - 1 + pad_xz) {
                        staging.set_id(fx, -1, fz, floor_id);
                    }
                }
            }
        }
        for v in &rec.voxels {
            let remapped = apply_palette_remap(&v.block, palette_remap);
            let (canon, _) = staging.palette.normalize_spec(&remapped);
            let bid = staging.palette.get_or_insert(&canon);
            staging.set_id(v.x, v.y, v.z, bid);
        }

        let cx = (rec.size[0] as f32) * 0.5;
        let cy = (rec.size[1] as f32) * 0.5 - 0.1;
        let cz = (rec.size[2] as f32) * 0.5;
        let sx = (rec.size[0] as f32).max(1.5);
        let sy = (rec.size[1] as f32).max(1.5);
        let sz = (rec.size[2] as f32).max(1.5);
        let radius = (sx * sx + sy * sy + sz * sz).sqrt() * 0.5;
        let dist = (radius * 2.45).max(4.6);
        let cam = match rec.mount.as_str() {
            "wall" => {
                // View from front (-Z outward side) at subtle 32° hero oblique angle so backing wall is behind!
                let yaw = 32.0f32.to_radians();
                let pitch = 14.0f32.to_radians();
                [
                    cx + dist * pitch.cos() * yaw.sin(),
                    cy + dist * pitch.sin(),
                    cz - dist * pitch.cos() * yaw.cos(),
                ]
            }
            "ceiling" => {
                // Slightly lower pitch looking cleanly across & upward at ceiling-suspended fixture
                let yaw = 36.0f32.to_radians();
                let pitch = (-12.0f32).to_radians();
                [
                    cx + dist * pitch.cos() * yaw.sin(),
                    cy + dist * pitch.sin(),
                    cz + dist * pitch.cos() * yaw.cos(),
                ]
            }
            _ => {
                let yaw = 38.0f32.to_radians();
                let pitch = 24.0f32.to_radians();
                [
                    cx + dist * pitch.cos() * yaw.sin(),
                    cy + dist * pitch.sin(),
                    cz + dist * pitch.cos() * yaw.cos(),
                ]
            }
        };

        let detail_view = crate::gpu::CameraView::new(
            cam,
            [cx, cy, cz],
            42.0,
            [cell, cell],
            (dist * 4.0).max(48.0),
            "day",
            None,
        );
        // Prefer GPU Vanilla 2x RGSS SSAA (ultra-crisp sub-blocks!), fallback to CPU raycaster
        let tile_rgba: Option<ImageBuffer<Rgba<u8>, Vec<u8>>> =
            crate::gpu::gpu_render_camera_rgba_ex(
                &staging,
                &detail_view,
                &crate::gpu::RenderSettings::vanilla(),
                None,
            )
            .and_then(|raw| ImageBuffer::<Rgba<u8>, Vec<u8>>::from_raw(cell, cell, raw))
            .or_else(|| {
                let png = render_camera_png(&staging, &detail_view);
                crate::io_guard::decode_image_standard(&png)
                    .ok()
                    .map(|im| im.to_rgba8())
            });

        let gx = (i as u32) % cols;
        let gy = (i as u32) / cols;
        let ox = pad + gx * (cell + pad);
        let oy = pad + gy * (cell + pad);
        if let Some(tile) = tile_rgba {
            for py in 0..cell {
                for px in 0..cell {
                    canvas.put_pixel(ox + px, oy + py, *tile.get_pixel(px, py));
                }
            }
        }
        // High-contrast #1..#9 badge
        for by in 6..34u32 {
            for bx in 6..52u32 {
                canvas.put_pixel(ox + bx, oy + by, Rgba([10, 12, 16, 225]));
            }
        }
        let num_ch = char::from_digit((i + 1) as u32, 10).unwrap_or('?');
        draw_badge_digit(
            &mut canvas,
            ox + 12,
            oy + 11,
            '#',
            2,
            Rgba([56, 189, 248, 255]),
        );
        draw_badge_digit(
            &mut canvas,
            ox + 28,
            oy + 11,
            num_ch,
            2,
            Rgba([255, 255, 255, 255]),
        );

        legend.push(json!({
            "index": i + 1,
            "id": rec.id,
            "name_zh": rec.name_zh,
            "name_en": rec.name_en,
            "tree_path": rec.tree_path,
            "scale": rec.scale,
            "size": rec.size,
            "blocks": rec.voxels.len(),
        }));
    }

    let mut out = Cursor::new(Vec::new());
    canvas
        .write_to(&mut out, image::ImageFormat::Png)
        .map_err(|e| format!("Encode detail contact sheet failed: {}", e))?;
    Ok((out.into_inner(), legend))
}

// ============================================================================
// v1.1.1 One-to-Many Reference Cluster & Shared-Invariant / Variation-Axis Induction
// ("树状映射易僵化 -> 一对多召回 -> 禁直接照搬 -> 学多的共性再生成")
// ============================================================================

/// Classify a block spec into a broad architectural material role family for cross-specimen commonality learning.
pub(super) fn classify_detail_material_role(block_spec: &str) -> &'static str {
    let b = block_spec
        .split('[')
        .next()
        .unwrap_or(block_spec)
        .trim_start_matches("minecraft:")
        .to_lowercase();
    if b.contains("lantern")
        || b.contains("torch")
        || b.contains("froglight")
        || b.contains("glowstone")
        || b.contains("sea_lantern")
        || b.contains("candle")
        || b.contains("shroomlight")
        || b.contains("campfire")
        || b.contains("end_rod")
        || b.contains("redstone_lamp")
    {
        "warm_or_accent_lighting"
    } else if b.contains("leaves")
        || b.contains("bamboo")
        || b.contains("moss")
        || b.contains("vine")
        || b.contains("azalea")
        || b.contains("lily")
        || b.contains("flower")
        || b.contains("fern")
        || b.contains("sapling")
        || b.contains("petals")
    {
        "foliage_nature"
    } else if b.contains("glass") || b.contains("pane") {
        "glazing_screen"
    } else if b.contains("copper") || b.contains("prismarine") {
        "copper_or_glazed_trim"
    } else if b.contains("iron")
        || b.contains("chain")
        || b.contains("anvil")
        || b.contains("cauldron")
        || b.contains("bell")
        || b.contains("hopper")
        || b.contains("lightning_rod")
        || b.contains("gold")
    {
        "metal_hardware"
    } else if b.contains("calcite")
        || b.contains("quartz")
        || b.contains("diorite")
        || b.contains("white_concrete")
        || b.contains("white_terracotta")
        || b.contains("snow")
    {
        "light_plaster_or_marble"
    } else if b.contains("deepslate")
        || b.contains("blackstone")
        || b.contains("basalt")
        || b.contains("obsidian")
    {
        "dark_slate_or_roof_tile"
    } else if b.contains("sandstone")
        || b.contains("terracotta")
        || b.contains("brick")
        || b.contains("mud")
    {
        "warm_masonry_or_terracotta"
    } else if b.contains("stone")
        || b.contains("andesite")
        || b.contains("tuff")
        || b.contains("cobble")
        || b.contains("granite")
    {
        "structural_stone_masonry"
    } else if b.contains("log")
        || b.contains("wood")
        || b.contains("plank")
        || b.contains("stair")
        || b.contains("slab")
        || b.contains("fence")
        || b.contains("trapdoor")
        || b.contains("door")
        || b.contains("sign")
        || b.contains("bookshelf")
        || b.contains("barrel")
        || b.contains("loom")
        || b.contains("lectern")
        || b.contains("bamboo")
        || b.contains("crimson")
        || b.contains("warped")
    {
        "timber_carpentry"
    } else if b.contains("water") {
        "water_feature"
    } else if b.contains("wool")
        || b.contains("carpet")
        || b.contains("banner")
        || b.contains("bed")
    {
        "textile_canopy_or_accent"
    } else {
        "other_prop"
    }
}

pub(super) fn recipe_material_roles(r: &MicroDetailRecipe) -> BTreeSet<String> {
    r.voxels
        .iter()
        .map(|v| classify_detail_material_role(&v.block).to_string())
        .collect()
}

/// Pairwise structural dissimilarity in `0.0..=1.0` between two L2 recipes (higher = more diverse).
pub(super) fn recipe_structural_dissimilarity(a: &MicroDetailRecipe, b: &MicroDetailRecipe) -> f32 {
    let mut score = 0.0f32;
    // 1. Sub-branch / leaf difference (0.28)
    if a.tree_path != b.tree_path {
        score += 0.28;
    }
    // 2. Bounding-box aspect & scale difference (0.22)
    let aw = a.size[0].max(1) as f32;
    let ah = a.size[1].max(1) as f32;
    let ad = a.size[2].max(1) as f32;
    let bw = b.size[0].max(1) as f32;
    let bh = b.size[1].max(1) as f32;
    let bd = b.size[2].max(1) as f32;
    let ar_a = ah / aw.max(ad);
    let ar_b = bh / bw.max(bd);
    let vol_a = (aw * ah * ad).ln();
    let vol_b = (bw * bh * bd).ln();
    let geom_diff = ((ar_a - ar_b).abs() / (ar_a.max(ar_b) + 0.5)).min(1.0) * 0.6
        + ((vol_a - vol_b).abs() / 3.0).min(1.0) * 0.4;
    score += 0.22 * geom_diff;

    // 3. Material role Jaccard distance (0.20)
    let ra = recipe_material_roles(a);
    let rb = recipe_material_roles(b);
    let inter_r = ra.intersection(&rb).count() as f32;
    let union_r = ra.union(&rb).count().max(1) as f32;
    score += 0.20 * (1.0 - inter_r / union_r);

    // 4. Joints & mount & gestalt difference (0.18)
    let ja: HashSet<String> = a
        .joints
        .iter()
        .map(|(k, v)| format!("{}:{}", k, v))
        .collect();
    let jb: HashSet<String> = b
        .joints
        .iter()
        .map(|(k, v)| format!("{}:{}", k, v))
        .collect();
    let j_dist = if ja.is_empty() && jb.is_empty() {
        0.0
    } else {
        1.0 - (ja.intersection(&jb).count() as f32 / ja.union(&jb).count().max(1) as f32)
    };
    let mg_diff = (if a.mount != b.mount { 0.5 } else { 0.0 })
        + (if a.gestalt_strategy != b.gestalt_strategy {
            0.5
        } else {
            0.0
        });
    score += 0.18 * (j_dist * 0.6 + mg_diff * 0.4);

    // 5. Semantic tags Jaccard distance (0.12)
    let ta: HashSet<&str> = a.semantic_tags.iter().map(|s| s.as_str()).collect();
    let tb: HashSet<&str> = b.semantic_tags.iter().map(|s| s.as_str()).collect();
    let t_dist = if ta.is_empty() && tb.is_empty() {
        0.0
    } else {
        1.0 - (ta.intersection(&tb).count() as f32 / ta.union(&tb).count().max(1) as f32)
    };
    score += 0.12 * t_dist;
    score.clamp(0.0, 1.0)
}
