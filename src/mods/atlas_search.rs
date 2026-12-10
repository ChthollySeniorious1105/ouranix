use super::*;

impl ModRegistry {
    /// Repack all live tiles (`0..tiles.len()`) into a crisp power-of-2 square RGBA atlas + PNG buffer!
    /// Automatically supports HD 32× / 64× Resource Pack overlays alongside 16× vanilla/mod tiles!
    pub(super) fn rebuild_packed_atlas(&mut self) {
        let n = self.tiles.len().max(1);
        let mut g: u32 = 32;
        while (g as usize) * (g as usize) < n && g < 256 {
            g *= 2;
        }
        let max_tpx = (4096 / g.max(1)).clamp(16, 64);
        let eff_tile_px: u32 = self
            .active_resource_pack
            .as_ref()
            .map(|rp| rp.tile_px.min(max_tpx).max(16))
            .unwrap_or(16);
        let apx = g * eff_tile_px;
        let row_bytes = (eff_tile_px * 4) as usize;
        let mut rgba = vec![0u8; (apx as usize) * (apx as usize) * 4];

        for (tidx, tile16) in self.tiles.iter().enumerate() {
            let tx = (tidx as u32) % g;
            let ty = (tidx as u32) / g;
            let rp_hit = self.active_resource_pack.as_ref().and_then(|rp| {
                rp.tile_overrides
                    .get(&(tidx as u16))
                    .map(|pix| (rp.tile_px, pix))
            });

            if let Some((rp_px, pix)) = rp_hit {
                let scaled_opt = if rp_px != eff_tile_px {
                    Some(crate::resource_pack::scale_rgba_tile(
                        pix,
                        rp_px,
                        eff_tile_px,
                    ))
                } else {
                    None
                };
                let src_buf: &[u8] = scaled_opt.as_deref().unwrap_or(pix.as_slice());
                for py in 0..eff_tile_px {
                    let dst_off = (((ty * eff_tile_px + py) * apx + tx * eff_tile_px) * 4) as usize;
                    let src_off = (py as usize) * row_bytes;
                    if dst_off + row_bytes <= rgba.len() && src_off + row_bytes <= src_buf.len() {
                        rgba[dst_off..dst_off + row_bytes]
                            .copy_from_slice(&src_buf[src_off..src_off + row_bytes]);
                    }
                }
            } else if eff_tile_px == 16 {
                for py in 0..16u32 {
                    let dst_off = (((ty * 16 + py) * apx + tx * 16) * 4) as usize;
                    let src_off = (py * 16 * 4) as usize;
                    if dst_off + 64 <= rgba.len() {
                        rgba[dst_off..dst_off + 64].copy_from_slice(&tile16[src_off..src_off + 64]);
                    }
                }
            } else {
                // Crisp integer nearest-neighbor upscale of 16x16 base/mod tile into eff_tile_px!
                for py in 0..eff_tile_px {
                    let sy = ((py * 16) / eff_tile_px).min(15);
                    let dst_row = (((ty * eff_tile_px + py) * apx + tx * eff_tile_px) * 4) as usize;
                    for px in 0..eff_tile_px {
                        let sx = ((px * 16) / eff_tile_px).min(15);
                        let si = ((sy * 16 + sx) * 4) as usize;
                        let di = dst_row + (px * 4) as usize;
                        if di + 4 <= rgba.len() {
                            rgba[di..di + 4].copy_from_slice(&tile16[si..si + 4]);
                        }
                    }
                }
            }
        }

        let mut png_buf = Vec::with_capacity((apx as usize) * (apx as usize) / 2);
        let enc = PngEncoder::new_with_quality(
            &mut png_buf,
            image::codecs::png::CompressionType::Fast,
            image::codecs::png::FilterType::Sub,
        );
        let _ = enc.write_image(&rgba, apx, apx, ColorType::Rgba8.into());

        self.tile_px = eff_tile_px;
        self.grid_cols = g;
        self.atlas_px = apx;
        self.atlas_rgba = Arc::new(rgba);
        self.atlas_png_bytes = png_buf;
        self.atlas_version = self.atlas_version.wrapping_add(1);

        // Update lightweight served atlas_meta.json (grid_cols, tile_px, atlas_px, tile_count, atlas_version, mod_count, resource_pack!)
        let mut meta = self.base_meta_json.clone();
        meta["tile_px"] = json!(self.tile_px);
        meta["grid_cols"] = json!(self.grid_cols);
        meta["atlas_px"] = json!(self.atlas_px);
        meta["tile_count"] = json!(self.tiles.len());
        meta["atlas_version"] = json!(self.atlas_version);
        meta["mod_count"] = json!(self.mods.len());
        meta["mod_block_count"] = json!(self.blocks.len());
        meta["custom_head_count"] = json!(self.custom_heads.len());
        meta["resource_pack"] = json!(self.active_resource_pack.as_ref().map(|rp| &rp.info));
        self.atlas_meta_bytes = serde_json::to_vec(&meta).unwrap_or_default();
        self.refresh_anim_pack();
    }

    /// Apply a pre-extracted `LoadedBaseAtlas` (e.g. from async startup extraction) without
    /// blocking any locks while reading/decoding the `.jar` file.
    pub fn apply_loaded_base_atlas(
        &mut self,
        loaded: crate::base_atlas::LoadedBaseAtlas,
    ) -> (bool, String, u32, u64) {
        let base_n = loaded.base_tiles.len();
        self.base_tiles = loaded.base_tiles;
        for i in 0..base_n.min(self.tiles.len()) {
            self.tiles[i] = self.base_tiles[i];
        }
        self.atlas_source = loaded.source_label.clone();
        self.atlas_is_fallback = loaded.is_procedural_fallback;
        self.allow_auto_mc_jar = true;
        self.base_diagnostics = loaded.diagnostics;
        self.rebuild_packed_atlas();
        crate::gpu::reload_gpu_atlas(
            &self.atlas_rgba,
            self.grid_cols,
            self.tile_px,
            self.atlas_px,
        );
        (
            self.atlas_is_fallback,
            self.atlas_source.clone(),
            self.grid_cols,
            self.atlas_version,
        )
    }

    /// Hot-reload the vanilla base texture atlas from `client_jars/` (or local MC launchers),
    /// updating live WebGL2 & GPU textures in-place without restarting Ouranix!
    pub fn reload_base_atlas_from_client_jars(
        &mut self,
    ) -> Result<(bool, String, u32, u64), String> {
        let _ = fs::create_dir_all(&self.client_jars_dir);
        let loaded = crate::base_atlas::load_or_synthesize_base_atlas_ex(
            &self.assets_dir,
            self.allow_auto_mc_jar,
        );
        Ok(self.apply_loaded_base_atlas(loaded))
    }

    /// Validate and store a user-supplied Minecraft Java client `.jar` inside `<root>/client_jars/`
    /// and immediately hot-reload vanilla block textures!
    pub fn import_client_jar_bytes(
        &mut self,
        bytes: &[u8],
        raw_filename: &str,
    ) -> Result<(String, String, bool, u32, u64), String> {
        if bytes.is_empty() || (bytes.len() as u64) > crate::io_guard::MAX_MC_JAR_BYTES {
            return Err(format!(
                "客户端 .jar 体积无效或超过上限（最大 {} MiB）",
                crate::io_guard::MAX_MC_JAR_BYTES / (1024 * 1024)
            ));
        }
        if !crate::base_atlas::jar_bytes_contain_vanilla_block_textures(bytes) {
            return Err(
                "该文件不是有效的 Minecraft Java 客户端 .jar（未找到 assets/minecraft/textures/block/stone.png）；请选择游戏版本目录下的客户端 .jar（如 1.21.11.jar）".to_string(),
            );
        }
        let _ = fs::create_dir_all(&self.client_jars_dir);
        let stem_raw = Path::new(raw_filename)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("minecraft-client");
        // Preserve single version dots (e.g. `1.21.11`) while neutralizing traversal/special chars & reserved names
        let mut clean_stem = String::with_capacity(stem_raw.len().min(96));
        let mut prev_dot = false;
        for c in stem_raw.trim().chars() {
            if clean_stem.chars().count() >= 96 {
                break;
            }
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                clean_stem.push(c);
                prev_dot = false;
            } else if c == '.' && !prev_dot && !clean_stem.is_empty() {
                clean_stem.push('.');
                prev_dot = true;
            } else {
                clean_stem.push('_');
                prev_dot = false;
            }
        }
        let clean_stem = clean_stem.trim_matches(|c| c == '.' || c == ' ' || c == '_');
        let candidate = if clean_stem.is_empty() {
            "minecraft-client.jar".to_string()
        } else {
            format!("{}.jar", clean_stem)
        };
        let safe_name = if crate::io_guard::validate_single_filename(&candidate).is_ok() {
            candidate
        } else {
            format!(
                "{}.jar",
                crate::io_guard::sanitize_safe_stem(stem_raw, "minecraft-client")
            )
        };
        let dst = self.client_jars_dir.join(&safe_name);
        crate::projects::write_file_atomic(&dst, bytes, false)?;
        let (is_fallback, source, grid_cols, atlas_version) =
            self.reload_base_atlas_from_client_jars()?;
        if is_fallback {
            let _ = fs::remove_file(&dst);
            return Err("客户端 .jar 贴图数量不足（需 >= 64 张原版方块贴图），请确认选择的是完整 Minecraft 客户端 .jar".to_string());
        }
        Ok((safe_name, source, is_fallback, grid_cols, atlas_version))
    }

    /// Rebuild and publish the live `.png.mcmeta` + built-in vanilla animated atlas pack for WebGL2 & GPU MP4!
    pub fn refresh_anim_pack(&self) {
        let mut combined: Vec<crate::anim_tex::AnimatedTile> = Vec::new();
        let mut claimed: HashSet<u16> = HashSet::new();

        // 1. Active Resource Pack `.png.mcmeta` animations (highest priority for vanilla slots)
        if let Some(ref rp) = self.active_resource_pack {
            for (&tile_idx, raw) in &rp.animated_overrides {
                let total_ticks = raw.schedule.iter().map(|s| s.duration_ticks).sum();
                combined.push(crate::anim_tex::AnimatedTile {
                    tile_idx,
                    name: raw.name.clone(),
                    tile_px: raw.src_tile_px,
                    interpolate: raw.interpolate,
                    total_ticks,
                    schedule: raw.schedule.clone(),
                    frames_rgba: raw.frames_rgba.clone(),
                });
                claimed.insert(tile_idx);
            }
        }

        // 2. Imported Mod JAR `.png.mcmeta` & vertical strip animations
        for (&tile_idx, raw) in &self.animated_mod_tiles {
            if claimed.insert(tile_idx) {
                let total_ticks = raw.schedule.iter().map(|s| s.duration_ticks).sum();
                combined.push(crate::anim_tex::AnimatedTile {
                    tile_idx,
                    name: raw.name.clone(),
                    tile_px: raw.src_tile_px,
                    interpolate: raw.interpolate,
                    total_ticks,
                    schedule: raw.schedule.clone(),
                    frames_rgba: raw.frames_rgba.clone(),
                });
            }
        }

        // 3. Built-in vanilla animated strips (water, lava, sea_lantern, prismarine, magma, campfire, portal)
        let vanilla_anims = crate::anim_tex::build_builtin_vanilla_animations(
            &self.atlas_rgba,
            self.grid_cols,
            self.tile_px,
            &self.vanilla_block_tiles,
            &claimed,
        );
        combined.extend(vanilla_anims);

        let pack = crate::anim_tex::build_anim_atlas_pack(
            self.atlas_version,
            self.grid_cols,
            self.tile_px,
            self.atlas_px,
            combined,
        );
        crate::anim_tex::set_active_anim_pack(pack);
    }

    /// Rich searchable mod block catalog for AI MCP (`ouranix_list_mod_blocks`) & Ouranix Studio Mod Drawer!
    pub fn search_blocks(
        &self,
        namespace: Option<&str>,
        query: Option<&str>,
        shape: Option<&str>,
        color: Option<&str>,
        limit: usize,
        offset: usize,
    ) -> Value {
        let ns_f = namespace
            .map(|s| s.trim().to_lowercase())
            .filter(|s| !s.is_empty());
        let q_tokens: Vec<String> = query
            .unwrap_or("")
            .trim()
            .to_lowercase()
            .split_whitespace()
            .map(|s| s.to_string())
            .collect();
        let shape_f = shape
            .map(|s| s.trim().to_lowercase())
            .filter(|s| !s.is_empty());
        let color_f = color
            .map(|s| s.trim().to_lowercase())
            .filter(|s| !s.is_empty());

        let mut matched: Vec<&ModBlockEntry> = Vec::new();
        for b in self.blocks.values() {
            if let Some(ref ns) = ns_f
                && &b.namespace != ns
                && &b.mod_id != ns
            {
                continue;
            }
            if let Some(ref sf) = shape_f {
                let ok = match sf.as_str() {
                    "emissive" | "light" => b.emissive,
                    "transparent" | "glass" => b.transparent,
                    "plant" | "prop" | "decor" => {
                        matches!(
                            b.shape_hint.as_str(),
                            "cross_plant" | "decor" | "furniture" | "panel" | "beam" | "pipe"
                        ) || b.categories.iter().any(|c| c == "decor")
                    }
                    other => b.shape_hint == other,
                };
                if !ok {
                    continue;
                }
            }
            if let Some(ref cf) = color_f
                && !color_bucket_matches(b.rgb, cf)
            {
                continue;
            }
            if !q_tokens.is_empty() {
                let hay = format!(
                    "{} {} {} {}",
                    b.id,
                    b.display_name_en.to_lowercase(),
                    b.display_name_zh.to_lowercase(),
                    b.categories.join(" ")
                );
                if !q_tokens.iter().all(|tok| hay.contains(tok)) {
                    continue;
                }
            }
            matched.push(b);
        }

        // Relevance-rank matched mod blocks so exact names and true architectural full cubes surface BEFORE
        // template prop variants (e.g. `yuushya:red_bricks` ranks #1 ahead of `yuushya:audio_large_red_bricks`)!
        let q_joined_under = q_tokens.join("_");
        let prefer_structural = shape_f.is_none() || shape_f.as_deref() == Some("full_cube");
        matched.sort_by(|a, b| {
            let score = |e: &ModBlockEntry| -> (u8, u8, usize) {
                let exact_rank = if !q_joined_under.is_empty() {
                    if e.local_name == q_joined_under || e.id == q_joined_under {
                        0
                    } else if e.local_name.starts_with(&q_joined_under)
                        || e.local_name.ends_with(&format!("_{}", q_joined_under))
                    {
                        1
                    } else {
                        2
                    }
                } else {
                    1
                };
                let shape_rank = if prefer_structural {
                    match e.shape_hint.as_str() {
                        "full_cube" if !e.has_custom_model => 0,
                        "full_cube" => 1,
                        "stairs" | "slab" | "wall" | "fence" | "pane" | "door" | "trapdoor" => 2,
                        "beam" | "pipe" | "panel" => 3,
                        "furniture" | "decor" | "cross_plant" => 4,
                        _ => 3,
                    }
                } else {
                    0
                };
                (exact_rank, shape_rank, e.local_name.len())
            };
            score(a).cmp(&score(b)).then_with(|| a.id.cmp(&b.id))
        });

        let total_matched = matched.len();
        let lim = limit.clamp(1, 200);
        let page: Vec<Value> = matched
            .into_iter()
            .skip(offset)
            .take(lim)
            .map(|b| {
                let (hex, luma, roughness, bbox, hollow_pct, visual) =
                    self.compute_block_visual_summary(b);
                json!({
                    "id": b.id,
                    "name_en": b.display_name_en,
                    "name_zh": b.display_name_zh,
                    "shape": b.shape_hint,
                    "side_tile": b.side_tile,
                    "rgb": b.rgb,
                    "hex": hex,
                    "luma": luma,
                    "roughness": roughness,
                    "bbox": bbox,
                    "hollow_pct": hollow_pct,
                    "visual": visual,
                    "emissive": b.emissive,
                    "transparent": b.transparent,
                    "has_custom_model": b.has_custom_model,
                    "model_boxes": b.model_boxes,
                    "categories": b.categories,
                    "properties": b.properties,
                })
            })
            .collect();

        json!({
            "total_mod_blocks": self.blocks.len(),
            "total_matched": total_matched,
            "offset": offset,
            "returned": page.len(),
            "atlas_grid_cols": self.grid_cols,
            "atlas_version": self.atlas_version,
            "blocks": page
        })
    }

    /// Compute compact, zero-vision-friendly visual summary metadata directly from live tile RGBA
    /// and optional 3D `ModBlockModelDef` boxes: `(hex, luma_0_100, roughness, bbox_whd, hollow_pct, one_line_visual)`.
    pub(super) fn compute_block_visual_summary(
        &self,
        b: &ModBlockEntry,
    ) -> (String, u8, &'static str, [f32; 3], u8, String) {
        let rgb_f = [
            b.rgb[0] as f32 / 255.0,
            b.rgb[1] as f32 / 255.0,
            b.rgb[2] as f32 / 255.0,
        ];
        let hex = crate::color_gradient::rgb_to_hex(rgb_f);
        let lab = crate::color_gradient::rgb_to_lab(rgb_f);
        let luma = lab[0].round().clamp(0.0, 100.0) as u8;

        // Analyze live 16x16 side tile for luminance texture roughness + alpha cutout coverage
        let (roughness, opaque_tex_frac) = if let Some(tile) = self.tiles.get(b.side_tile as usize)
        {
            let mut sum_y = 0.0f32;
            let mut sum_y2 = 0.0f32;
            let mut opaque_n = 0u32;
            for px in tile.as_chunks::<4>().0 {
                if px[3] >= 128 {
                    let y = 0.299 * px[0] as f32 + 0.587 * px[1] as f32 + 0.114 * px[2] as f32;
                    sum_y += y;
                    sum_y2 += y * y;
                    opaque_n += 1;
                }
            }
            let frac = opaque_n as f32 / 256.0;
            let r_label = if opaque_n >= 4 {
                let mean = sum_y / opaque_n as f32;
                let var = (sum_y2 / opaque_n as f32 - mean * mean).max(0.0);
                let std = var.sqrt();
                if std < 10.0 {
                    "smooth"
                } else if std < 26.0 {
                    "textured"
                } else {
                    "noisy"
                }
            } else {
                "smooth"
            };
            (r_label, frac)
        } else {
            ("textured", 1.0f32)
        };

        // Compute 3D bounding dimensions & solid fill fraction from custom 3D model boxes or shape hint
        let (raw_bbox, geom_fill) = if let Some(ref mdef) = b.model_def {
            if let Some(cm) = mdef.models.iter().find(|m| !m.elements.is_empty()) {
                let mut bmin = [f32::INFINITY; 3];
                let mut bmax = [f32::NEG_INFINITY; 3];
                let mut vol_sum = 0.0f32;
                for el in &cm.elements {
                    for a in 0..3 {
                        let lo = el.from[a].min(el.to[a]);
                        let hi = el.from[a].max(el.to[a]);
                        bmin[a] = bmin[a].min(lo);
                        bmax[a] = bmax[a].max(hi);
                    }
                    let vx = (el.to[0].clamp(0.0, 1.0) - el.from[0].clamp(0.0, 1.0)).abs();
                    let vy = (el.to[1].clamp(0.0, 1.0) - el.from[1].clamp(0.0, 1.0)).abs();
                    let vz = (el.to[2].clamp(0.0, 1.0) - el.from[2].clamp(0.0, 1.0)).abs();
                    vol_sum += vx * vy * vz;
                }
                let dx = (bmax[0] - bmin[0]).clamp(0.05, 4.0);
                let dy = (bmax[1] - bmin[1]).clamp(0.05, 4.0);
                let dz = (bmax[2] - bmin[2]).clamp(0.05, 4.0);
                ([dx, dy, dz], vol_sum.clamp(0.02, 1.0))
            } else {
                ([1.0, 1.0, 1.0], 1.0)
            }
        } else {
            match b.shape_hint.as_str() {
                "full_cube" => ([1.0, 1.0, 1.0], 1.0),
                "slab" => ([1.0, 0.5, 1.0], 0.50),
                "stairs" => ([1.0, 1.0, 1.0], 0.75),
                "wall" => ([0.5, 1.0, 0.5], 0.30),
                "fence" | "fence_gate" => ([0.25, 1.0, 0.25], 0.16),
                "pane" | "bars" => ([1.0, 1.0, 0.15], 0.12),
                "door" => ([1.0, 1.0, 0.2], 0.19),
                "trapdoor" => ([1.0, 0.2, 1.0], 0.19),
                "lantern" => ([0.4, 0.55, 0.4], 0.15),
                "carpet" | "pressure_plate" => ([1.0, 0.05, 1.0], 0.06),
                "cross_plant" | "torch" | "chain" | "rod" => ([0.4, 0.8, 0.4], 0.08),
                _ => ([1.0, 1.0, 1.0], 0.85),
            }
        };

        let round05 = |v: f32| ((v * 20.0).round() / 20.0).max(0.05);
        let bbox = [
            round05(raw_bbox[0]),
            round05(raw_bbox[1]),
            round05(raw_bbox[2]),
        ];
        let tex_factor = if b.has_cutout || b.transparent {
            opaque_tex_frac.clamp(0.05, 1.0)
        } else {
            1.0
        };
        let solid_frac = (geom_fill * tex_factor).clamp(0.0, 1.0);
        let hollow_pct = ((1.0 - solid_frac) * 100.0).round().clamp(0.0, 100.0) as u8;

        let mut tags = String::new();
        if b.emissive {
            tags.push_str(" emissive");
        }
        if b.transparent {
            tags.push_str(" transparent");
        }
        let visual = format!(
            "{} L{} {} {:.2}x{:.2}x{:.2} hollow:{}%{}",
            hex, luma, roughness, bbox[0], bbox[1], bbox[2], hollow_pct, tags
        );
        (hex, luma, roughness, bbox, hollow_pct, visual)
    }
}
