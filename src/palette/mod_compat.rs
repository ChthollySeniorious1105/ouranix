use super::shapes::{
    BlockShape, LiveModConnKind, classify_shape, extract_prop, parse_facing, shape_connects,
};
use super::{ModBlockVisual, Palette};
use std::collections::BTreeMap;
use std::sync::Arc;

impl Palette {
    pub(super) fn classify_mod_shape(hint: &str, base: &str, full_spec: &str) -> BlockShape {
        let inferred = classify_shape(base, full_spec);
        if inferred != BlockShape::FullCube {
            return inferred;
        }
        match hint {
            "stairs" => {
                let shape_kind = match extract_prop(full_spec, "shape") {
                    Some("outer_left") => 1,
                    Some("outer_right") => 2,
                    Some("inner_left") => 3,
                    Some("inner_right") => 4,
                    _ => 0,
                };
                BlockShape::Stair {
                    facing: parse_facing(full_spec),
                    top: matches!(extract_prop(full_spec, "half"), Some("top")),
                    shape_kind,
                }
            }
            "slab" => match extract_prop(full_spec, "type") {
                Some("double") => BlockShape::FullCube,
                Some("top") => BlockShape::SlabTop,
                _ => BlockShape::SlabBottom,
            },
            "wall" => BlockShape::WallPost,
            "fence" => BlockShape::FencePost,
            "fence_gate" => BlockShape::FenceGate {
                facing: parse_facing(full_spec),
                open: matches!(extract_prop(full_spec, "open"), Some("true")),
            },
            "pane" => BlockShape::PaneThin,
            "door" => BlockShape::Door {
                facing: parse_facing(full_spec),
                open: matches!(extract_prop(full_spec, "open"), Some("true")),
            },
            "trapdoor" => BlockShape::Trapdoor {
                facing: parse_facing(full_spec),
                top: matches!(extract_prop(full_spec, "half"), Some("top")),
                open: matches!(extract_prop(full_spec, "open"), Some("true")),
            },
            "lantern" => BlockShape::Lantern {
                hanging: matches!(extract_prop(full_spec, "hanging"), Some("true")),
            },
            "chain" => {
                let axis = match extract_prop(full_spec, "axis") {
                    Some("x") => 1,
                    Some("z") => 2,
                    _ => 0,
                };
                BlockShape::ChainRod { axis }
            }
            "carpet" => BlockShape::Carpet,
            "torch" => BlockShape::Torch,
            "sign" => BlockShape::Sign {
                wall: false,
                facing: parse_facing(full_spec),
            },
            "banner" => BlockShape::Banner {
                wall: false,
                facing: parse_facing(full_spec),
            },
            "bed" => BlockShape::Bed,
            "cross_plant" => BlockShape::CrossPlant,
            _ => BlockShape::FullCube,
        }
    }

    /// Synchronize dynamically imported Mod JAR textures & block metadata into this World's Palette (O(1) Arc atlas swap!).
    /// Also upgrades any already-referenced modded block IDs in-place so existing chunks gain real mod textures immediately!
    pub fn sync_from_mods(&mut self, reg: &crate::mods::ModRegistry) -> bool {
        self.grid_cols = reg.grid_cols;
        self.tile_px = reg.tile_px;
        self.atlas_px = reg.atlas_px;
        self.atlas_rgba = Arc::clone(&reg.atlas_rgba);
        let rp_rgb = reg
            .active_resource_pack
            .as_ref()
            .map(|rp| &rp.rgb_overrides);
        self.mod_blocks.clear();
        for (k, mb) in &reg.blocks {
            let is_solid_full_cube = mb.shape_hint == "full_cube"
                && !mb.transparent
                && !mb.has_cutout
                && mb.model_def.as_ref().is_none_or(|d| {
                    d.bake_for_spec(
                        &mb.id,
                        &mb.properties,
                        mb.transparent,
                        mb.emissive,
                        mb.has_cutout,
                    )
                    .is_none_or(|bm| bm.is_opaque_full_cube)
                });
            self.mod_blocks.insert(
                k.clone(),
                ModBlockVisual {
                    top_tile: mb.top_tile,
                    side_tile: mb.side_tile,
                    bottom_tile: mb.bottom_tile,
                    rgb: mb.rgb,
                    transparent: mb.transparent,
                    emissive: mb.emissive,
                    has_cutout: mb.has_cutout,
                    shape_hint: mb.shape_hint.clone(),
                    is_solid_full_cube,
                    properties: mb.properties.clone(),
                    model_def: mb.model_def.clone(),
                },
            );
        }
        self.custom_heads.clear();
        for (hid, rh) in &reg.custom_heads {
            self.custom_heads.insert(
                hid.clone(),
                crate::custom_heads::CustomHeadPaletteEntry {
                    face_tiles: rh.face_tiles,
                    hat_tiles: rh.hat_tiles,
                    hat_masks: rh.hat_masks,
                    emissive: rh.def.emissive,
                    avg_rgb: rh.def.avg_rgb,
                },
            );
        }
        let mut refreshed_any = false;
        let fallback_tile = self
            .meta_blocks
            .get("stone_bricks")
            .map(|f| (f.side, f.rgb))
            .unwrap_or((0, [150, 150, 150]));
        // Snapshot atlas params so we can re-check live cutout alpha on vanilla blocks after hot-reloading client.jar / resource packs
        let grid_cols = self.grid_cols as usize;
        let tile_px = self.tile_px as usize;
        let atlas_px = self.atlas_px as usize;
        let atlas_rgba = Arc::clone(&self.atlas_rgba);
        let tile_has_cutout = |tile: u16| -> bool {
            if grid_cols == 0 || tile_px == 0 || atlas_px == 0 {
                return false;
            }
            let Some(needed) = atlas_px
                .checked_mul(atlas_px)
                .and_then(|n| n.checked_mul(4))
            else {
                return false;
            };
            if atlas_rgba.len() < needed {
                return false;
            }
            let ti = tile as usize;
            let tx = (ti % grid_cols) * tile_px;
            let ty = (ti / grid_cols) * tile_px;
            if tx + tile_px > atlas_px || ty + tile_px > atlas_px {
                return false;
            }
            let rgba = atlas_rgba.as_slice();
            for py in ty..(ty + tile_px) {
                let row = py * atlas_px;
                for px in tx..(tx + tile_px) {
                    if rgba[(row + px) * 4 + 3] < 245 {
                        return true;
                    }
                }
            }
            false
        };
        for vis in &mut self.id_to_vis {
            let block_key = vis.full_spec.split('[').next().unwrap_or(&vis.full_spec);
            if block_key.starts_with("minecraft:") {
                let short = block_key.strip_prefix("minecraft:").unwrap_or(block_key);
                if matches!(short, "player_head" | "player_wall_head")
                    && let Some(hid) = extract_prop(&vis.full_spec, "ouranix_head")
                    && let Some(ch) = self.custom_heads.get(hid)
                {
                    let is_wall = short.contains("_wall_");
                    let rotation = extract_prop(&vis.full_spec, "rotation")
                        .and_then(|s| s.parse::<u8>().ok())
                        .unwrap_or(0)
                        & 15;
                    let wall_facing = match extract_prop(&vis.full_spec, "facing") {
                        Some("south") => 1,
                        Some("east") => 2,
                        Some("west") => 3,
                        _ => 0,
                    };
                    vis.top_tile = ch.face_tiles[crate::custom_heads::HEAD_TOP];
                    vis.side_tile = ch.face_tiles[crate::custom_heads::HEAD_FRONT];
                    vis.bottom_tile = ch.face_tiles[crate::custom_heads::HEAD_BOTTOM];
                    vis.rgb = ch.avg_rgb;
                    vis.transparent = false;
                    vis.emissive = ch.emissive;
                    vis.is_full_cube = false;
                    vis.baked_model = Some(crate::custom_heads::build_custom_head_baked_model(
                        is_wall,
                        rotation,
                        wall_facing,
                        ch.face_tiles,
                        ch.hat_tiles,
                        ch.hat_masks,
                    ));
                    refreshed_any = true;
                    continue;
                }
                if let Some(ov_rgb) = rp_rgb.and_then(|m| m.get(short)) {
                    vis.rgb = *ov_rgb;
                } else if let Some(mb) = self.meta_blocks.get(short) {
                    vis.rgb = mb.rgb;
                }
                if short != "air" && vis.baked_model.is_none() {
                    let has_cutout = Self::is_non_occluding_vanilla_cube(&vis.base_name)
                        || tile_has_cutout(vis.top_tile)
                        || (vis.side_tile != vis.top_tile && tile_has_cutout(vis.side_tile))
                        || (vis.bottom_tile != vis.top_tile
                            && vis.bottom_tile != vis.side_tile
                            && tile_has_cutout(vis.bottom_tile));
                    let next_full =
                        vis.shape == BlockShape::FullCube && !vis.transparent && !has_cutout;
                    if vis.is_full_cube != next_full {
                        vis.is_full_cube = next_full;
                        refreshed_any = true;
                    }
                }
            } else {
                if let Some(mb) = self.mod_blocks.get(block_key) {
                    let shape =
                        Self::classify_mod_shape(&mb.shape_hint, &vis.base_name, &vis.full_spec);
                    let transparent = mb.transparent && !matches!(shape, BlockShape::CrossPlant);
                    let baked = mb
                        .model_def
                        .as_ref()
                        .and_then(|d| {
                            d.bake_for_spec(
                                &vis.full_spec,
                                &mb.properties,
                                transparent,
                                mb.emissive,
                                mb.has_cutout,
                            )
                        })
                        .map(Arc::new);
                    let is_full = match &baked {
                        Some(bm) => bm.is_opaque_full_cube,
                        None => shape == BlockShape::FullCube && !transparent && !mb.has_cutout,
                    };
                    let live_mod_conn =
                        Self::classify_live_mod_conn(&vis.full_spec, &vis.base_name, mb);
                    vis.top_tile = mb.top_tile;
                    vis.side_tile = mb.side_tile;
                    vis.bottom_tile = mb.bottom_tile;
                    vis.rgb = mb.rgb;
                    vis.transparent = transparent;
                    vis.emissive = mb.emissive;
                    vis.shape = shape;
                    vis.is_full_cube = is_full;
                    vis.baked_model = baked;
                    vis.live_mod_conn = live_mod_conn;
                    refreshed_any = true;
                } else {
                    // Mod was removed or unloaded: reset stale tile indices & custom models to safe vanilla fallback!
                    let (ft, frgb) = fallback_tile;
                    if vis.top_tile != ft
                        || vis.side_tile != ft
                        || vis.bottom_tile != ft
                        || vis.baked_model.is_some()
                        || vis.live_mod_conn.is_some()
                    {
                        vis.top_tile = ft;
                        vis.side_tile = ft;
                        vis.bottom_tile = ft;
                        vis.rgb = frgb;
                        vis.baked_model = None;
                        vis.live_mod_conn = None;
                        vis.is_full_cube = vis.shape == BlockShape::FullCube && !vis.transparent;
                        refreshed_any = true;
                    }
                }
            }
        }
        refreshed_any
    }

    /// Returns `true` ONLY when `id` is a loaded mod block whose compiled 3D geometry is an opaque solid full cube
    /// (excludes chairs, stools, columns, pipes, girders, ladders, lamps, cutouts, and translucent blocks).
    pub fn is_mod_solid_full_cube(&self, id: &str) -> bool {
        let block_key = id.split('[').next().unwrap_or(id);
        self.mod_blocks
            .get(block_key)
            .is_some_and(|m| m.is_solid_full_cube)
    }

    pub(super) fn classify_live_mod_conn(
        full_spec: &str,
        base: &str,
        mb: &ModBlockVisual,
    ) -> Option<LiveModConnKind> {
        mb.model_def.as_ref()?;
        let mp = &mb.properties;
        let has_val = |k: &str, v: &str| mp.get(k).is_some_and(|vs| vs.iter().any(|s| s == v));

        // Never override explicit connection properties set by user or `resolve_world`!
        let has_explicit =
            |keys: &[&str]| keys.iter().any(|k| extract_prop(full_spec, k).is_some());

        // 1. Create `metal_girder` (`x`, `z`, `top`, `bottom`)
        if has_val("x", "true")
            && has_val("z", "true")
            && mp.contains_key("top")
            && mp.contains_key("bottom")
        {
            if has_explicit(&["x", "z", "top", "bottom"]) {
                return None;
            }
            return Some(LiveModConnKind::GirderXZ);
        }

        let has_4dir = mp.contains_key("north")
            && mp.contains_key("south")
            && mp.contains_key("east")
            && mp.contains_key("west");
        if !has_4dir {
            return None;
        }

        // 2. Modded 4-way walls (`low`/`tall`/`none` + optional `up`)
        if has_val("north", "low") || has_val("north", "tall") {
            if has_explicit(&["north", "south", "east", "west", "up"]) {
                return None;
            }
            return Some(LiveModConnKind::WallLowTall {
                has_up: mp.contains_key("up"),
                has_tall: has_val("north", "tall"),
            });
        }

        // 3. Modded 6-way pipes (`up` + `down` + 4-dir boolean) & 4-way bars/fences/panes
        if has_val("north", "true")
            && !base.ends_with("_fence_gate")
            && !base.ends_with("_gate")
            && !base.contains("vine")
            && !base.contains("lichen")
        {
            let has_up = has_val("up", "true");
            let has_down = has_val("down", "true");
            if has_up && has_down {
                if has_explicit(&["north", "south", "east", "west", "up", "down"]) {
                    return None;
                }
                return Some(LiveModConnKind::Pipe6Way);
            }
            if has_explicit(&["north", "south", "east", "west", "up"]) {
                return None;
            }
            if base.contains("bars")
                || base.contains("pane")
                || base.contains("fence")
                || base.contains("railing")
                || base.contains("balustrade")
                || base.contains("balcony")
                || base.contains("hedge")
                || base.contains("grate")
                || base.contains("lattice")
                || base.contains("window")
            {
                return Some(LiveModConnKind::Bool4Way {
                    has_up_post: has_up && !has_down,
                });
            }
        }
        None
    }

    /// Compute compact neighbor bitmask for a bare connectable mod block.
    /// `nb_ids` follows canonical face order: `[0=+Y up, 1=-Y down, 2=+X east, 3=-X west, 4=+Z south, 5=-Z north]`.
    pub fn live_mod_conn_mask(&self, id: u16, kind: LiveModConnKind, nb_ids: [u16; 6]) -> u16 {
        let my_vis = self.vis(id);
        let my_head = my_vis
            .full_spec
            .split('[')
            .next()
            .unwrap_or(&my_vis.full_spec);
        let is_air_or_water = |nid: u16| nid == 0 || self.vis(nid).is_water;

        match kind {
            LiveModConnKind::Bool4Way { .. } | LiveModConnKind::WallLowTall { .. } => {
                let connects_h = |nid: u16| -> bool {
                    if is_air_or_water(nid) {
                        return false;
                    }
                    let nv = self.vis(nid);
                    let nh = nv.full_spec.split('[').next().unwrap_or(&nv.full_spec);
                    if nh == my_head || nv.is_full_cube {
                        return true;
                    }
                    if shape_connects(my_vis.shape, nv) {
                        return true;
                    }
                    matches!(
                        nv.live_mod_conn,
                        Some(
                            LiveModConnKind::Bool4Way { .. } | LiveModConnKind::WallLowTall { .. }
                        )
                    ) || matches!(nv.shape, BlockShape::FenceGate { .. })
                };
                let mut m = 0u16;
                if connects_h(nb_ids[2]) {
                    m |= 1 << 0;
                } // east
                if connects_h(nb_ids[3]) {
                    m |= 1 << 1;
                } // west
                if connects_h(nb_ids[4]) {
                    m |= 1 << 2;
                } // south
                if connects_h(nb_ids[5]) {
                    m |= 1 << 3;
                } // north
                if !is_air_or_water(nb_ids[0]) {
                    let av = self.vis(nb_ids[0]);
                    if av.is_full_cube
                        || matches!(av.live_mod_conn, Some(LiveModConnKind::WallLowTall { .. }))
                        || matches!(av.shape, BlockShape::WallPost)
                    {
                        m |= 1 << 4; // above solid -> wall tall
                    } else {
                        m |= 1 << 5; // above non-cube -> force wall up=true
                    }
                }
                m
            }
            LiveModConnKind::Pipe6Way => {
                let connects_p = |nid: u16| -> bool {
                    if is_air_or_water(nid) {
                        return false;
                    }
                    let nv = self.vis(nid);
                    let nh = nv.full_spec.split('[').next().unwrap_or(&nv.full_spec);
                    nh == my_head
                        || matches!(nv.live_mod_conn, Some(LiveModConnKind::Pipe6Way))
                        || nv.base_name.contains("pipe")
                        || nv.base_name.contains("tank")
                        || nv.base_name.contains("pump")
                        || nv.base_name.contains("valve")
                        || nv.base_name.contains("spout")
                        || nv.base_name.contains("drain")
                        || nv.base_name.contains("basin")
                        || nv.base_name.contains("boiler")
                        || nv.base_name.contains("steam_engine")
                };
                let mut m = 0u16;
                if connects_p(nb_ids[0]) {
                    m |= 1 << 0;
                } // up
                if connects_p(nb_ids[1]) {
                    m |= 1 << 1;
                } // down
                if connects_p(nb_ids[2]) {
                    m |= 1 << 2;
                } // east
                if connects_p(nb_ids[3]) {
                    m |= 1 << 3;
                } // west
                if connects_p(nb_ids[4]) {
                    m |= 1 << 4;
                } // south
                if connects_p(nb_ids[5]) {
                    m |= 1 << 5;
                } // north
                m
            }
            LiveModConnKind::GirderXZ => {
                let is_girder = |nid: u16| -> bool {
                    if is_air_or_water(nid) {
                        return false;
                    }
                    let nv = self.vis(nid);
                    let nh = nv.full_spec.split('[').next().unwrap_or(&nv.full_spec);
                    nh == my_head || nv.base_name.contains("girder")
                };
                let is_vert_attach = |nid: u16| -> bool {
                    if is_air_or_water(nid) {
                        return false;
                    }
                    let nv = self.vis(nid);
                    nv.base_name.contains("girder")
                        || nv.is_full_cube
                        || matches!(
                            nv.shape,
                            BlockShape::WallPost | BlockShape::FencePost | BlockShape::PaneThin
                        )
                        || nv.live_mod_conn.is_some()
                };
                let mut has_x = is_girder(nb_ids[2]) || is_girder(nb_ids[3]);
                let mut has_z = is_girder(nb_ids[4]) || is_girder(nb_ids[5]);
                if !has_x && !has_z {
                    let solid_e = !is_air_or_water(nb_ids[2]) && self.vis(nb_ids[2]).is_full_cube;
                    let solid_w = !is_air_or_water(nb_ids[3]) && self.vis(nb_ids[3]).is_full_cube;
                    let solid_s = !is_air_or_water(nb_ids[4]) && self.vis(nb_ids[4]).is_full_cube;
                    let solid_n = !is_air_or_water(nb_ids[5]) && self.vis(nb_ids[5]).is_full_cube;
                    if solid_e && solid_w {
                        has_x = true;
                    } else if solid_n && solid_s {
                        has_z = true;
                    }
                }
                let mut m = 0u16;
                if has_x {
                    m |= 1 << 0;
                }
                if has_z {
                    m |= 1 << 1;
                }
                if (has_x ^ has_z) && is_vert_attach(nb_ids[0]) {
                    m |= 1 << 2;
                } // top
                if (has_x ^ has_z) && is_vert_attach(nb_ids[1]) {
                    m |= 1 << 3;
                } // bottom
                m
            }
        }
    }

    /// Bake the exact connected `BakedBlockModel` for `(id, kind, mask)` without mutating world voxels.
    pub fn bake_live_mod_conn(
        &self,
        id: u16,
        kind: LiveModConnKind,
        mask: u16,
    ) -> Option<Arc<crate::mod_models::BakedBlockModel>> {
        let vis = self.vis(id);
        let head = vis.full_spec.split('[').next().unwrap_or(&vis.full_spec);
        let mb = self.mod_blocks.get(head)?;
        let mdef = mb.model_def.as_ref()?;
        let spec = match kind {
            LiveModConnKind::Bool4Way { has_up_post } => {
                let ce = (mask & 1) != 0;
                let cw = (mask & 2) != 0;
                let cs = (mask & 4) != 0;
                let cn = (mask & 8) != 0;
                let tf = |b: bool| if b { "true" } else { "false" };
                if has_up_post {
                    let up = !((cn && cs && !ce && !cw) || (ce && cw && !cn && !cs));
                    format!(
                        "{}[east={},north={},south={},up={},west={}]",
                        head,
                        tf(ce),
                        tf(cn),
                        tf(cs),
                        tf(up),
                        tf(cw)
                    )
                } else {
                    format!(
                        "{}[east={},north={},south={},west={}]",
                        head,
                        tf(ce),
                        tf(cn),
                        tf(cs),
                        tf(cw)
                    )
                }
            }
            LiveModConnKind::WallLowTall { has_up, has_tall } => {
                let ce = (mask & 1) != 0;
                let cw = (mask & 2) != 0;
                let cs = (mask & 4) != 0;
                let cn = (mask & 8) != 0;
                let above_solid = (mask & 16) != 0;
                let above_noncube = (mask & 32) != 0;
                let arm = |c: bool| {
                    if !c {
                        "none"
                    } else if has_tall && above_solid {
                        "tall"
                    } else {
                        "low"
                    }
                };
                let straight = (cn && cs && !ce && !cw) || (ce && cw && !cn && !cs);
                let up = !straight || above_noncube;
                if has_up {
                    format!(
                        "{}[east={},north={},south={},up={},west={}]",
                        head,
                        arm(ce),
                        arm(cn),
                        arm(cs),
                        if up { "true" } else { "false" },
                        arm(cw)
                    )
                } else {
                    format!(
                        "{}[east={},north={},south={},west={}]",
                        head,
                        arm(ce),
                        arm(cn),
                        arm(cs),
                        arm(cw)
                    )
                }
            }
            LiveModConnKind::Pipe6Way => {
                let tf = |bit: u16| {
                    if (mask & (1 << bit)) != 0 {
                        "true"
                    } else {
                        "false"
                    }
                };
                format!(
                    "{}[down={},east={},north={},south={},up={},west={}]",
                    head,
                    tf(1),
                    tf(2),
                    tf(5),
                    tf(4),
                    tf(0),
                    tf(3)
                )
            }
            LiveModConnKind::GirderXZ => {
                let tf = |bit: u16| {
                    if (mask & (1 << bit)) != 0 {
                        "true"
                    } else {
                        "false"
                    }
                };
                format!(
                    "{}[bottom={},top={},x={},z={}]",
                    head,
                    tf(3),
                    tf(2),
                    tf(0),
                    tf(1)
                )
            }
        };
        mdef.bake_for_spec(
            &spec,
            &mb.properties,
            vis.transparent,
            mb.emissive,
            mb.has_cutout,
        )
        .map(Arc::new)
    }

    /// Resolve `(top_tile, side_tile, bottom_tile)` for a Copycat material block spec
    /// (supports both vanilla blocks and loaded mod blocks without mutating `Palette`).
    pub fn resolve_copycat_material_tiles(&self, raw_mat: &str) -> Option<(u16, u16, u16)> {
        let head = raw_mat.trim().split('[').next().unwrap_or("").trim();
        if head.is_empty() || head == "air" || head == "minecraft:air" {
            return None;
        }
        let lc = head.to_ascii_lowercase();
        if let Some(mb) = self.mod_blocks.get(&lc) {
            return Some((mb.top_tile, mb.side_tile, mb.bottom_tile));
        }
        let short = lc.strip_prefix("minecraft:").unwrap_or(&lc);
        let canonical = self.aliases.get(short).map(String::as_str).unwrap_or(short);
        if let Some(entry) = self.meta_blocks.get(canonical) {
            return Some((entry.top, entry.side, entry.bottom));
        }
        if let Some(&existing_id) = self
            .spec_to_id
            .get(&lc)
            .or_else(|| self.spec_to_id.get(short))
        {
            let v = self.vis(existing_id);
            return Some((v.top_tile, v.side_tile, v.bottom_tile));
        }
        None
    }

    /// Compact deterministic cache key for Copycat dynamic geometry/material deduplication.
    pub fn copycat_cache_key(copycat: &crate::world::CopycatData) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        copycat.be_id.hash(&mut h);
        copycat.material.hash(&mut h);
        for (k, v) in &copycat.material_data {
            k.hash(&mut h);
            v.material.hash(&mut h);
        }
        h.finish()
    }

    fn make_copycat_aabb_box(
        bmin: [f32; 3],
        bmax: [f32; 3],
        tiles: (u16, u16, u16),
    ) -> crate::mod_models::BakedBox {
        use crate::mod_models::{BakedBox, BakedFace};
        let [x0, y0, z0] = bmin;
        let [x1, y1, z1] = bmax;
        let make_face = |tile: u16, uv: [f32; 4]| BakedFace {
            present: true,
            tile,
            uv,
            uv_rot: 0,
            tint: false,
            cullface: 255,
        };
        let faces = [
            make_face(tiles.0, [x0, z0, x1, z1]),             // +Y Up
            make_face(tiles.2, [x0, 1.0 - z1, x1, 1.0 - z0]), // -Y Down
            make_face(tiles.1, [1.0 - z1, 1.0 - y1, 1.0 - z0, 1.0 - y0]), // +X East
            make_face(tiles.1, [z0, 1.0 - y1, z1, 1.0 - y0]), // -X West
            make_face(tiles.1, [x0, 1.0 - y1, x1, 1.0 - y0]), // +Z South
            make_face(tiles.1, [1.0 - x1, 1.0 - y1, 1.0 - x0, 1.0 - y0]), // -Z North
        ];
        BakedBox {
            bmin,
            bmax,
            has_rot: false,
            rot: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            trans: [0.0, 0.0, 0.0],
            faces,
        }
    }

    fn copycat_subpart_bounds(base: &str, part_key: &str) -> ([f32; 3], [f32; 3]) {
        let k = part_key.trim().to_ascii_lowercase();
        // Copycats+ `copycat_byte` 8 sub-voxel octants (0.5 x 0.5 x 0.5)
        let is_top = k.contains("top") || k.starts_with("upper");
        let is_bot = k.contains("bottom") || k.starts_with("lower");
        let is_east = k.contains("east");
        let is_west = k.contains("west");
        let is_south = k.contains("south");
        let is_north = k.contains("north");
        if (is_top || is_bot) && (is_east || is_west) && (is_south || is_north) {
            let (x0, x1) = if is_east { (0.5, 1.0) } else { (0.0, 0.5) };
            let (y0, y1) = if is_top { (0.5, 1.0) } else { (0.0, 0.5) };
            let (z0, z1) = if is_south { (0.5, 1.0) } else { (0.0, 0.5) };
            return ([x0, y0, z0], [x1, y1, z1]);
        }
        // `copycat_board` 6 thin face plates (1/16 thick)
        if base.contains("board") {
            let t = 1.0 / 16.0;
            return match k.as_str() {
                "up" | "top" => ([0.0, 1.0 - t, 0.0], [1.0, 1.0, 1.0]),
                "down" | "bottom" => ([0.0, 0.0, 0.0], [1.0, t, 1.0]),
                "east" => ([1.0 - t, 0.0, 0.0], [1.0, 1.0, 1.0]),
                "west" => ([0.0, 0.0, 0.0], [t, 1.0, 1.0]),
                "south" => ([0.0, 0.0, 1.0 - t], [1.0, 1.0, 1.0]),
                "north" => ([0.0, 0.0, 0.0], [1.0, 1.0, t]),
                _ => ([0.0, 0.0, 0.0], [1.0, t, 1.0]),
            };
        }
        // `copycat_half_panel` / `copycat_slab` / multi-half parts
        if base.contains("half_panel") {
            let t = 3.0 / 16.0;
            return match k.as_str() {
                "second" | "right" | "top" | "upper" | "east" => ([0.5, 0.0, 0.0], [1.0, t, 1.0]),
                _ => ([0.0, 0.0, 0.0], [0.5, t, 1.0]),
            };
        }
        match k.as_str() {
            "top" | "upper" | "second" => ([0.0, 0.5, 0.0], [1.0, 1.0, 1.0]),
            "bottom" | "lower" | "first" => ([0.0, 0.0, 0.0], [1.0, 0.5, 1.0]),
            "north" => ([0.0, 0.0, 0.0], [1.0, 1.0, 0.5]),
            "south" => ([0.0, 0.0, 0.5], [1.0, 1.0, 1.0]),
            "west" => ([0.0, 0.0, 0.0], [0.5, 1.0, 1.0]),
            "east" => ([0.5, 0.0, 0.0], [1.0, 1.0, 1.0]),
            _ => ([0.0, 0.0, 0.0], [1.0, 1.0, 1.0]),
        }
    }

    fn synthesize_cleanroom_copycat_boxes(
        base: &str,
        full_spec: &str,
        tiles: (u16, u16, u16),
    ) -> Vec<crate::mod_models::BakedBox> {
        let facing = extract_prop(full_spec, "facing").unwrap_or("up");
        let half = extract_prop(full_spec, "half").unwrap_or("bottom");
        let t_panel = 3.0 / 16.0;

        if base.contains("copycat_panel") {
            let (bmin, bmax) = match facing {
                "down" => ([0.0, 1.0 - t_panel, 0.0], [1.0, 1.0, 1.0]),
                "north" => ([0.0, 0.0, 1.0 - t_panel], [1.0, 1.0, 1.0]),
                "south" => ([0.0, 0.0, 0.0], [1.0, 1.0, t_panel]),
                "east" => ([0.0, 0.0, 0.0], [t_panel, 1.0, 1.0]),
                "west" => ([1.0 - t_panel, 0.0, 0.0], [1.0, 1.0, 1.0]),
                _ => ([0.0, 0.0, 0.0], [1.0, t_panel, 1.0]),
            };
            return vec![Self::make_copycat_aabb_box(bmin, bmax, tiles)];
        }
        if base.contains("copycat_step") {
            let (y0, y1) = if half == "top" {
                (0.5, 1.0)
            } else {
                (0.0, 0.5)
            };
            let (bmin, bmax) = match facing {
                "south" => ([0.0, y0, 0.5], [1.0, y1, 1.0]),
                "east" => ([0.5, y0, 0.0], [1.0, y1, 1.0]),
                "west" => ([0.0, y0, 0.0], [0.5, y1, 1.0]),
                _ => ([0.0, y0, 0.0], [1.0, y1, 0.5]),
            };
            return vec![Self::make_copycat_aabb_box(bmin, bmax, tiles)];
        }
        if base.contains("copycat_vertical_step") {
            let (bmin, bmax) = match facing {
                "south" => ([0.5, 0.0, 0.5], [1.0, 1.0, 1.0]),
                "east" => ([0.5, 0.0, 0.0], [1.0, 1.0, 0.5]),
                "west" => ([0.0, 0.0, 0.5], [0.5, 1.0, 1.0]),
                _ => ([0.0, 0.0, 0.0], [0.5, 1.0, 0.5]),
            };
            return vec![Self::make_copycat_aabb_box(bmin, bmax, tiles)];
        }
        if base.contains("copycat_slab") {
            let b = if half == "top" {
                ([0.0, 0.5, 0.0], [1.0, 1.0, 1.0])
            } else {
                ([0.0, 0.0, 0.0], [1.0, 0.5, 1.0])
            };
            return vec![Self::make_copycat_aabb_box(b.0, b.1, tiles)];
        }
        if base.contains("copycat_beam") {
            return vec![Self::make_copycat_aabb_box(
                [0.25, 0.0, 0.25],
                [0.75, 1.0, 0.75],
                tiles,
            )];
        }
        vec![Self::make_copycat_aabb_box(
            [0.0, 0.0, 0.0],
            [1.0, 1.0, 1.0],
            tiles,
        )]
    }

    /// Dynamically bake a Create / Copycats+ sub-voxel block model textured with its BlockEntity's
    /// real `Material` / `material_data` tiles (works in WebGL2 Studio, CPU raycast, and GPU raycast).
    pub fn bake_copycat_model(
        &self,
        bid: u16,
        copycat: &crate::world::CopycatData,
    ) -> Option<Arc<crate::mod_models::BakedBlockModel>> {
        let vis = self.vis(bid);
        let fallback_tiles = (vis.top_tile, vis.side_tile, vis.bottom_tile);

        // 1. Multi-state Copycats+ (`copycats:copycat_byte`, `copycat_half_panel`, `copycat_board`, ...)
        if !copycat.material_data.is_empty() {
            let mut boxes = Vec::with_capacity(copycat.material_data.len());
            for (part_key, sub) in &copycat.material_data {
                let tiles = self
                    .resolve_copycat_material_tiles(&sub.material)
                    .unwrap_or(fallback_tiles);
                let (bmin, bmax) = Self::copycat_subpart_bounds(&vis.base_name, part_key);
                boxes.push(Self::make_copycat_aabb_box(bmin, bmax, tiles));
            }
            if !boxes.is_empty() {
                return Some(Arc::new(crate::mod_models::BakedBlockModel {
                    boxes,
                    casts_shadow: true,
                    is_opaque_full_cube: false,
                }));
            }
        }

        // 2. Single-material Create / Copycats+ (`create:copycat_panel`, `create:copycat_step`, ...)
        let tiles = copycat
            .material
            .as_deref()
            .and_then(|m| self.resolve_copycat_material_tiles(m))
            .unwrap_or(fallback_tiles);

        if let Some(ref base_baked) = vis.baked_model {
            let mut remapped = (**base_baked).clone();
            for b in &mut remapped.boxes {
                for (fidx, f) in b.faces.iter_mut().enumerate() {
                    if !f.present {
                        continue;
                    }
                    f.tile = match fidx {
                        0 => tiles.0,
                        1 => tiles.2,
                        _ => tiles.1,
                    };
                    f.tint = false;
                }
            }
            return Some(Arc::new(remapped));
        }

        let boxes = Self::synthesize_cleanroom_copycat_boxes(&vis.base_name, &vis.full_spec, tiles);
        Some(Arc::new(crate::mod_models::BakedBlockModel {
            boxes,
            casts_shadow: true,
            is_opaque_full_cube: false,
        }))
    }

    /// For modded blocks loaded from a JAR, returns `Some(true)` if the block's `blockstates/*.json` declares `prop`,
    /// `Some(false)` if it does NOT declare `prop`, and `None` for vanilla blocks.
    pub fn mod_block_allows_prop(&self, full_spec: &str, prop: &str) -> Option<bool> {
        let block_key = full_spec.split('[').next().unwrap_or(full_spec);
        if block_key.starts_with("minecraft:") {
            return None;
        }
        self.mod_blocks
            .get(block_key)
            .map(|m| m.properties.contains_key(prop))
    }

    /// Returns the full declared blockstate property map (`prop_name -> allowed_values`) for any loaded modded block.
    pub fn mod_block_props(&self, full_spec: &str) -> Option<&BTreeMap<String, Vec<String>>> {
        let block_key = full_spec.split('[').next().unwrap_or(full_spec);
        if block_key.starts_with("minecraft:") {
            return None;
        }
        self.mod_blocks.get(block_key).map(|m| &m.properties)
    }

    /// Patch a single atlas tile in-place (copy-on-write via `Arc::make_mut`) for animated `.png.mcmeta` frames!
    pub fn patch_tile_rgba(&mut self, tile_idx: u16, tile_rgba: &[u8]) {
        let tpx = self.tile_px as usize;
        let g = self.grid_cols as usize;
        let apx = self.atlas_px as usize;
        let ti = tile_idx as usize;
        if tpx == 0 || g == 0 || ti >= g * g || tile_rgba.len() < tpx * tpx * 4 {
            return;
        }
        let tx = ti % g;
        let ty = ti / g;
        let row_bytes = tpx * 4;
        let dst = Arc::make_mut(&mut self.atlas_rgba);
        for py in 0..tpx {
            let src_off = py * row_bytes;
            let dst_off = ((ty * tpx + py) * apx + tx * tpx) * 4;
            if dst_off + row_bytes <= dst.len() {
                dst[dst_off..dst_off + row_bytes]
                    .copy_from_slice(&tile_rgba[src_off..src_off + row_bytes]);
            }
        }
    }
}
