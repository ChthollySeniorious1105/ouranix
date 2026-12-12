use super::*;
use crate::color_gradient::{is_architectural_gradient_block, lab_to_lch, rgb_to_hex, rgb_to_lab};
use serde_json::{Value, json};

/// Configuration for `ouranix_capture_camera(preset="palette_sheet")`.
pub struct PaletteSheetOpts<'a> {
    pub family: &'a str,
    pub face: &'a str,
    pub query: &'a str,
    pub blocks: &'a [String],
    pub tile_size: u32,
    pub cols: u32,
    pub limit: usize,
    pub max_roughness: f32,
    pub exclude_gravity: bool,
    pub include_mods: bool,
}

#[derive(Clone)]
struct SwatchItem {
    id: String,
    short_label: String,
    tile: u16,
    family_idx: usize,
    family_name: &'static str,
    hex: String,
    lab_l: f32,
    chroma: f32,
    hue_deg: f32,
    roughness: f32,
    is_mod: bool,
}

const FAMILY_META: &[(&str, &str)] = &[
    ("neutral_stone", "NEUTRAL STONE & SLATE"),
    ("warm_wood_sand", "WARM WOOD, SAND & OCHRE"),
    ("red_terracotta", "RED, BRICK & TERRACOTTA"),
    ("green_copper", "GREEN, MOSS & OXIDIZED COPPER"),
    ("blue_slate", "BLUE, CYAN & PRISMARINE"),
    ("purple_plum", "PURPLE, PLUM & AMETHYST"),
];

fn classify_hue_family(chroma: f32, hue_deg: f32) -> (usize, &'static str) {
    if chroma < 9.5 {
        return (0, FAMILY_META[0].0);
    }
    if !(28.0..332.0).contains(&hue_deg) {
        return (2, FAMILY_META[2].0);
    }
    if (28.0..112.0).contains(&hue_deg) {
        return (1, FAMILY_META[1].0);
    }
    if (112.0..202.0).contains(&hue_deg) {
        return (3, FAMILY_META[3].0);
    }
    if (202.0..282.0).contains(&hue_deg) {
        return (4, FAMILY_META[4].0);
    }
    (5, FAMILY_META[5].0)
}

fn matches_family_filter(filter: &str, family_name: &str, lab_l: f32) -> bool {
    let f = filter.trim().to_ascii_lowercase();
    if f.is_empty() || f == "all" || f == "*" {
        return true;
    }
    match f.as_str() {
        "neutral" | "stone" | "gray" | "grey" | "neutral_stone" => family_name == "neutral_stone",
        "white" | "pale" | "light" | "white_pale" => {
            family_name == "neutral_stone" && lab_l >= 68.0
        }
        "dark" | "black" | "slate" => family_name == "neutral_stone" && lab_l <= 42.0,
        "warm" | "wood" | "brown" | "sand" | "warm_stone" | "wood_brown" | "warm_wood_sand" => {
            family_name == "warm_wood_sand"
        }
        "red" | "brick" | "terracotta" | "terracotta_red" | "red_terracotta" => {
            family_name == "red_terracotta"
        }
        "green" | "copper" | "moss" | "copper_green" | "green_copper" => {
            family_name == "green_copper"
        }
        "blue" | "cyan" | "blue_slate" => family_name == "blue_slate",
        "purple" | "magenta" | "plum" | "purple_plum" => family_name == "purple_plum",
        other => family_name.contains(other),
    }
}

fn shorten_swatch_label(id: &str, max_chars: usize) -> String {
    let clean = id.strip_prefix("minecraft:").unwrap_or(id);
    if clean.len() <= max_chars {
        return clean.to_string();
    }
    let compact = clean
        .replace("weathered_", "wth_")
        .replace("oxidized_", "oxd_")
        .replace("exposed_", "exp_")
        .replace("polished_", "pol_")
        .replace("stripped_", "str_")
        .replace("concrete_powder", "c_pwd")
        .replace("concrete", "concr")
        .replace("terracotta", "terra")
        .replace("blackstone", "blkst")
        .replace("cobblestone", "cobbl")
        .replace("sandstone", "sandst")
        .replace("deepslate", "deepsl")
        .replace("prismarine", "prism");
    if compact.len() <= max_chars {
        compact
    } else {
        compact.chars().take(max_chars).collect()
    }
}

fn draw_rect_filled(
    img: &mut ImageBuffer<Rgba<u8>, Vec<u8>>,
    x0: u32,
    y0: u32,
    w: u32,
    h: u32,
    color: Rgba<u8>,
) {
    let iw = img.width();
    let ih = img.height();
    let x1 = (x0.saturating_add(w)).min(iw);
    let y1 = (y0.saturating_add(h)).min(ih);
    for y in y0.min(ih)..y1 {
        for x in x0.min(iw)..x1 {
            img.put_pixel(x, y, color);
        }
    }
}

/// Render a visual block palette contact sheet PNG directly from the active live `world.palette`
/// (`atlas_rgba`), grouped by perceptual hue family and sorted dark->light (`L*`) & smooth->rough.
pub fn try_render_palette_sheet_png(
    world: &World,
    opts: &PaletteSheetOpts<'_>,
) -> Result<(Vec<u8>, Value), String> {
    let pal = &world.palette;
    let face_l = opts.face.trim().to_ascii_lowercase();
    let query_l = opts.query.trim().to_ascii_lowercase();
    let max_rough = opts.max_roughness.clamp(0.05, 1.0);
    let limit = opts.limit.clamp(8, 256);

    let mut entries = pal.catalog_color_entries();
    if !opts.blocks.is_empty() {
        let mut wanted: Vec<String> = Vec::with_capacity(opts.blocks.len());
        for raw in opts.blocks {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                continue;
            }
            let (full, base) = pal.normalize_spec(trimmed);
            let bare = full.strip_prefix("minecraft:").unwrap_or(&full);
            let key = bare.split('[').next().unwrap_or(&base).to_string();
            wanted.push(key);
        }
        entries.retain(|e| {
            let bare = e.0.strip_prefix("minecraft:").unwrap_or(&e.0);
            wanted.iter().any(|w| w == &e.0 || w == bare)
        });
    }

    let mut items: Vec<SwatchItem> = Vec::new();
    for (name, side_tile, top_tile, fallback_rgb, transparent, emissive, is_mod) in entries {
        if is_mod && !opts.include_mods {
            continue;
        }
        if transparent || emissive {
            continue;
        }
        if opts.blocks.is_empty() {
            if !is_mod {
                if !is_architectural_gradient_block(&name, opts.exclude_gravity) {
                    continue;
                }
                // Respect current world target MC version when showing vanilla palette
                if pal.target_version.substitute_vanilla_block(&name).is_some() {
                    continue;
                }
            } else if !pal.is_mod_solid_full_cube(&name) {
                continue;
            }
        }
        if !query_l.is_empty() && !name.to_ascii_lowercase().contains(&query_l) {
            continue;
        }
        let tile = if face_l == "top" { top_tile } else { side_tile };
        let (rgb_f, roughness) =
            if let Some((mean_rgb, rough, cov)) = pal.sample_tile_pixel_stats(tile) {
                if opts.blocks.is_empty() && (cov < 0.92 || rough > max_rough) {
                    continue;
                }
                (mean_rgb, rough)
            } else {
                (
                    [
                        fallback_rgb[0] as f32 / 255.0,
                        fallback_rgb[1] as f32 / 255.0,
                        fallback_rgb[2] as f32 / 255.0,
                    ],
                    0.15,
                )
            };
        let lab = rgb_to_lab(rgb_f);
        let lch = lab_to_lch(lab);
        let (family_idx, family_name) = classify_hue_family(lch[1], lch[2]);
        if opts.blocks.is_empty() && !matches_family_filter(opts.family, family_name, lch[0]) {
            continue;
        }
        let hex = rgb_to_hex(rgb_f);
        items.push(SwatchItem {
            short_label: shorten_swatch_label(&name, 14),
            id: name,
            tile,
            family_idx,
            family_name,
            hex,
            lab_l: lch[0],
            chroma: lch[1],
            hue_deg: lch[2],
            roughness,
            is_mod,
        });
    }

    if items.is_empty() {
        return Err(
            "No eligible architectural blocks matched the palette_sheet filters (try family='all', query='', or higher max_roughness)."
                .to_string(),
        );
    }

    // Group into families and sort dark -> light (L* ascending), then smooth -> rough
    let mut grouped: Vec<Vec<SwatchItem>> = vec![Vec::new(); FAMILY_META.len()];
    for it in items {
        grouped[it.family_idx].push(it);
    }
    for bucket in &mut grouped {
        bucket.sort_by(|a, b| {
            a.lab_l
                .total_cmp(&b.lab_l)
                .then_with(|| a.roughness.total_cmp(&b.roughness))
                .then_with(|| a.id.cmp(&b.id))
        });
    }

    // Proportional cap across non-empty families when total exceeds `limit`
    let total_raw: usize = grouped.iter().map(|b| b.len()).sum();
    if total_raw > limit {
        for bucket in &mut grouped {
            if bucket.is_empty() {
                continue;
            }
            let quota = ((bucket.len() * limit) / total_raw)
                .max(4)
                .min(bucket.len());
            if bucket.len() > quota {
                // Uniformly stride across the full L* dark-to-light range so tonal ramp stays intact
                let mut sampled = Vec::with_capacity(quota);
                for i in 0..quota {
                    let idx = if quota == 1 {
                        0
                    } else {
                        i * (bucket.len() - 1) / (quota - 1)
                    };
                    sampled.push(bucket[idx].clone());
                }
                *bucket = sampled;
            }
        }
    }

    let tile_sz = opts.tile_size.clamp(32, 96);
    let cols = opts.cols.clamp(4, 14);
    let cell_w = tile_sz.max(84) + 12;
    let label_h = 30u32;
    let cell_h = tile_sz + label_h + 10;
    let pad = 16u32;
    let header_h = 38u32;
    let band_hdr_h = 22u32;

    let active_bands: Vec<(usize, &Vec<SwatchItem>)> = grouped
        .iter()
        .enumerate()
        .filter(|(_, b)| !b.is_empty())
        .collect();

    let mut total_h = pad + header_h + 8;
    for (_, bucket) in &active_bands {
        let rows = (bucket.len() as u32).div_ceil(cols);
        total_h += band_hdr_h + 6 + rows * cell_h + 10;
    }
    total_h += pad;
    let total_w = pad * 2 + cols * cell_w;

    let bg = Rgba([16u8, 20, 28, 255]);
    let mut canvas: ImageBuffer<Rgba<u8>, Vec<u8>> = ImageBuffer::from_pixel(total_w, total_h, bg);

    // Top title banner
    draw_rect_filled(
        &mut canvas,
        0,
        0,
        total_w,
        header_h + 8,
        Rgba([24, 31, 44, 255]),
    );
    let total_shown: usize = active_bands.iter().map(|(_, b)| b.len()).sum();
    let title = format!(
        "OURANIX LIVE PALETTE SHEET  |  MC {}  |  {} BLOCKS  |  SORT: DARK->LIGHT (L*) & SMOOTH->ROUGH",
        pal.target_version.as_str(),
        total_shown
    );
    crate::vision::draw_text_badge(
        &mut canvas,
        [pad as i32, 10],
        &title,
        1,
        [248, 250, 252],
        [24, 31, 44],
        1.0,
    );

    let mut cursor_y = pad + header_h + 8;
    let mut json_families: Vec<Value> = Vec::new();
    let mut json_entries: Vec<Value> = Vec::new();

    for (f_idx, bucket) in &active_bands {
        let (f_key, f_title) = FAMILY_META[*f_idx];
        draw_rect_filled(
            &mut canvas,
            pad,
            cursor_y,
            total_w.saturating_sub(pad * 2),
            band_hdr_h,
            Rgba([30, 41, 59, 255]),
        );
        let band_lbl = format!("{} ({})", f_title, bucket.len());
        crate::vision::draw_text_badge(
            &mut canvas,
            [(pad + 6) as i32, (cursor_y + 3) as i32],
            &band_lbl,
            1,
            [253, 224, 71],
            [30, 41, 59],
            1.0,
        );
        cursor_y += band_hdr_h + 6;

        let mut fam_ids: Vec<String> = Vec::with_capacity(bucket.len());
        for (i, it) in bucket.iter().enumerate() {
            fam_ids.push(it.id.clone());
            let col = (i as u32) % cols;
            let row = (i as u32) / cols;
            let cx = pad + col * cell_w;
            let cy = cursor_y + row * cell_h;

            // Card backing
            draw_rect_filled(
                &mut canvas,
                cx + 2,
                cy,
                cell_w.saturating_sub(4),
                cell_h.saturating_sub(4),
                Rgba([24, 30, 42, 255]),
            );

            // Blit crisp nearest-neighbor swatch directly from live atlas_rgba
            let tx0 = cx + (cell_w.saturating_sub(tile_sz)) / 2;
            let ty0 = cy + 4;
            for py in 0..tile_sz {
                let v = (py as f32 + 0.5) / tile_sz as f32;
                for px in 0..tile_sz {
                    let u = (px as f32 + 0.5) / tile_sz as f32;
                    let rgba = pal.sample_tile(it.tile, u, v);
                    let px_out = if rgba[3] < 255 {
                        let a = rgba[3] as f32 / 255.0;
                        let bg_c = 28.0 * (1.0 - a);
                        Rgba([
                            (rgba[0] as f32 * a + bg_c).round().clamp(0.0, 255.0) as u8,
                            (rgba[1] as f32 * a + bg_c).round().clamp(0.0, 255.0) as u8,
                            (rgba[2] as f32 * a + bg_c).round().clamp(0.0, 255.0) as u8,
                            255,
                        ])
                    } else {
                        Rgba(rgba)
                    };
                    if tx0 + px < total_w && ty0 + py < total_h {
                        canvas.put_pixel(tx0 + px, ty0 + py, px_out);
                    }
                }
            }

            // Crisp 1px swatch frame
            let border = Rgba([71, 85, 105, 255]);
            for px in 0..tile_sz {
                if tx0 + px < total_w && ty0 < total_h {
                    canvas.put_pixel(tx0 + px, ty0, border);
                }
                if tx0 + px < total_w && ty0 + tile_sz.saturating_sub(1) < total_h {
                    canvas.put_pixel(tx0 + px, ty0 + tile_sz.saturating_sub(1), border);
                }
            }
            for py in 0..tile_sz {
                if tx0 < total_w && ty0 + py < total_h {
                    canvas.put_pixel(tx0, ty0 + py, border);
                }
                if tx0 + tile_sz.saturating_sub(1) < total_w && ty0 + py < total_h {
                    canvas.put_pixel(tx0 + tile_sz.saturating_sub(1), ty0 + py, border);
                }
            }

            // Label line 1: block name
            let label_y = ty0 + tile_sz + 3;
            crate::vision::draw_text_badge(
                &mut canvas,
                [(cx + 4) as i32, label_y as i32],
                &it.short_label,
                1,
                [241, 245, 249],
                [24, 30, 42],
                1.0,
            );
            // Label line 2: L* luminance + roughness
            let metrics_lbl = format!(
                "L{:02} R{:02}",
                it.lab_l.round().clamp(0.0, 99.0) as u32,
                (it.roughness * 100.0).round().clamp(0.0, 99.0) as u32
            );
            crate::vision::draw_text_badge(
                &mut canvas,
                [(cx + 4) as i32, (label_y + 12) as i32],
                &metrics_lbl,
                1,
                [148, 163, 184],
                [24, 30, 42],
                1.0,
            );

            json_entries.push(json!({
                "id": it.id,
                "family": it.family_name,
                "hex": it.hex,
                "lab_l": (it.lab_l * 10.0).round() / 10.0,
                "chroma": (it.chroma * 10.0).round() / 10.0,
                "hue_deg": (it.hue_deg * 10.0).round() / 10.0,
                "roughness": (it.roughness * 1000.0).round() / 1000.0,
                "is_mod": it.is_mod,
            }));
        }

        json_families.push(json!({
            "family": f_key,
            "title": f_title,
            "count": bucket.len(),
            "blocks": fam_ids,
        }));

        let rows = (bucket.len() as u32).div_ceil(cols);
        cursor_y += rows * cell_h + 10;
    }

    let png = encode_rgba_image_png(&canvas, "render_palette_sheet_png")?;
    let meta = json!({
        "preset": "palette_sheet",
        "mc_version": pal.target_version.as_str(),
        "face": if face_l == "top" { "top" } else { "side" },
        "family_filter": if opts.family.is_empty() { "all" } else { opts.family },
        "blocks_count": total_shown,
        "tile_size": tile_sz,
        "resolution": [total_w, total_h],
        "families": json_families,
        "entries": json_entries,
    });
    Ok((png, meta))
}
