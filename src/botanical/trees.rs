use super::*;

pub(super) fn build_tree_palette(world: &mut World, species: &str, args: &Value) -> TreePalette {
    let (d_wood, d_twig, _d_slab, d_lm, d_la, d_lh, d_lit_a, d_lit_b, d_hang_a, d_hang_b) =
        match species {
            "bonsai_pine" => (
                "spruce_wood",
                "spruce_fence",
                "spruce_slab[type=top]",
                "spruce_leaves[persistent=true]",
                "dark_oak_leaves[persistent=true]",
                "azalea_leaves[persistent=true]",
                "moss_carpet",
                "fern",
                "spruce_leaves[persistent=true]",
                "vine[south=true]",
            ),
            "willow" => (
                "oak_wood",
                "oak_fence",
                "oak_slab[type=top]",
                "azalea_leaves[persistent=true]",
                "oak_leaves[persistent=true]",
                "flowering_azalea_leaves[persistent=true]",
                "moss_carpet",
                "short_grass",
                "azalea_leaves[persistent=true]",
                "oak_leaves[persistent=true]",
            ),
            "cherry" => (
                "cherry_wood",
                "cherry_fence",
                "cherry_slab[type=top]",
                "cherry_leaves[persistent=true]",
                "cherry_leaves[persistent=true]",
                "flowering_azalea_leaves[persistent=true]",
                "pink_petals[flower_amount=3]",
                "pink_petals[flower_amount=1]",
                "cherry_leaves[persistent=true]",
                "cherry_leaves[persistent=true]",
            ),
            "maple" => (
                "dark_oak_wood",
                "dark_oak_fence",
                "dark_oak_slab[type=top]",
                "nether_wart_block",
                "red_terracotta",
                "orange_terracotta",
                "red_carpet",
                "orange_carpet",
                "mangrove_leaves[persistent=true]",
                "nether_wart_block",
            ),
            "ginkgo" => (
                "oak_wood",
                "oak_fence",
                "oak_slab[type=top]",
                "yellow_terracotta",
                "birch_leaves[persistent=true]",
                "yellow_wool",
                "yellow_carpet",
                "moss_carpet",
                "birch_leaves[persistent=true]",
                "yellow_terracotta",
            ),
            "alpine_spruce" => (
                "spruce_wood",
                "spruce_fence",
                "spruce_slab[type=bottom]",
                "spruce_leaves[persistent=true]",
                "dark_oak_leaves[persistent=true]",
                "spruce_leaves[persistent=true]",
                "moss_carpet",
                "fern",
                "spruce_leaves[persistent=true]",
                "spruce_leaves[persistent=true]",
            ),
            "birch" => (
                "birch_wood",
                "birch_fence",
                "birch_slab[type=top]",
                "birch_leaves[persistent=true]",
                "oak_leaves[persistent=true]",
                "birch_leaves[persistent=true]",
                "moss_carpet",
                "short_grass",
                "birch_leaves[persistent=true]",
                "birch_leaves[persistent=true]",
            ),
            "dark_oak" => (
                "dark_oak_wood",
                "dark_oak_fence",
                "dark_oak_slab[type=top]",
                "dark_oak_leaves[persistent=true]",
                "oak_leaves[persistent=true]",
                "azalea_leaves[persistent=true]",
                "moss_carpet",
                "fern",
                "dark_oak_leaves[persistent=true]",
                "vine[south=true]",
            ),
            "acacia" => (
                "acacia_wood",
                "acacia_fence",
                "acacia_slab[type=top]",
                "acacia_leaves[persistent=true]",
                "oak_leaves[persistent=true]",
                "acacia_leaves[persistent=true]",
                "short_grass",
                "moss_carpet",
                "acacia_leaves[persistent=true]",
                "acacia_leaves[persistent=true]",
            ),
            "jungle" => (
                "jungle_wood",
                "jungle_fence",
                "jungle_slab[type=top]",
                "jungle_leaves[persistent=true]",
                "oak_leaves[persistent=true]",
                "azalea_leaves[persistent=true]",
                "fern",
                "moss_carpet",
                "vine[south=true]",
                "jungle_leaves[persistent=true]",
            ),
            "mangrove" => (
                "mangrove_wood",
                "mangrove_fence",
                "mangrove_slab[type=top]",
                "mangrove_leaves[persistent=true]",
                "oak_leaves[persistent=true]",
                "azalea_leaves[persistent=true]",
                "moss_carpet",
                "fern",
                "mangrove_leaves[persistent=true]",
                "vine[south=true]",
            ),
            "pale_oak" => (
                "pale_oak_wood",
                "pale_oak_fence",
                "pale_oak_slab[type=top]",
                "pale_oak_leaves[persistent=true]",
                "pale_oak_leaves[persistent=true]",
                "birch_leaves[persistent=true]",
                "moss_carpet",
                "pale_hanging_moss",
                "pale_hanging_moss",
                "pale_oak_leaves[persistent=true]",
            ),
            "palm" => (
                "jungle_wood",
                "jungle_fence",
                "jungle_slab[type=top]",
                "jungle_leaves[persistent=true]",
                "azalea_leaves[persistent=true]",
                "oak_leaves[persistent=true]",
                "short_grass",
                "moss_carpet",
                "jungle_leaves[persistent=true]",
                "jungle_leaves[persistent=true]",
            ),
            "cypress" => (
                "spruce_wood",
                "spruce_fence",
                "spruce_slab[type=top]",
                "spruce_leaves[persistent=true]",
                "dark_oak_leaves[persistent=true]",
                "moss_block",
                "moss_carpet",
                "fern",
                "spruce_leaves[persistent=true]",
                "spruce_leaves[persistent=true]",
            ),
            "dead_tree" => (
                "stripped_dark_oak_wood",
                "dark_oak_fence",
                "dark_oak_slab[type=top]",
                "air",
                "air",
                "air",
                "coarse_dirt",
                "fern",
                "air",
                "air",
            ),
            "fantasy" => (
                "warped_hyphae",
                "warped_fence",
                "warped_slab[type=top]",
                "cherry_leaves[persistent=true]",
                "amethyst_block",
                "flowering_azalea_leaves[persistent=true]",
                "pink_petals[flower_amount=2]",
                "moss_carpet",
                "cave_vines[berries=true]",
                "amethyst_block",
            ),
            _ => (
                "oak_wood",
                "oak_fence",
                "oak_slab[type=top]",
                "oak_leaves[persistent=true]",
                "azalea_leaves[persistent=true]",
                "flowering_azalea_leaves[persistent=true]",
                "moss_carpet",
                "short_grass",
                "oak_leaves[persistent=true]",
                "azalea_leaves[persistent=true]",
            ),
        };

    let wood_spec = args
        .get("log")
        .or_else(|| args.get("wood"))
        .and_then(|v| v.as_str())
        .map(|s| {
            // Convert `*_log` to full-bark `*_wood` automatically when user doesn't specify explicit axis,
            // so organic curved trunks never show ugly pale cut end-grain!
            if s.ends_with("_log") && !s.contains('[') {
                format!("{}_wood", s.trim_end_matches("_log"))
            } else {
                s.to_string()
            }
        })
        .unwrap_or_else(|| d_wood.to_string());

    let custom_leaf = args
        .get("leaves")
        .and_then(|v| v.as_str())
        .map(ensure_persistent_leaf);
    let (auto_alt, auto_hi) = match custom_leaf.as_deref().map(|s| {
        s.split('[')
            .next()
            .unwrap_or(s)
            .trim_start_matches("minecraft:")
    }) {
        Some("oak_leaves") => (
            Some("azalea_leaves[persistent=true]".to_string()),
            Some("flowering_azalea_leaves[persistent=true]".to_string()),
        ),
        Some("spruce_leaves") => (
            Some("dark_oak_leaves[persistent=true]".to_string()),
            Some("azalea_leaves[persistent=true]".to_string()),
        ),
        Some("dark_oak_leaves") => (
            Some("oak_leaves[persistent=true]".to_string()),
            Some("azalea_leaves[persistent=true]".to_string()),
        ),
        Some("birch_leaves") => (
            Some("oak_leaves[persistent=true]".to_string()),
            Some("birch_leaves[persistent=true]".to_string()),
        ),
        Some("cherry_leaves") => (
            Some("cherry_leaves[persistent=true]".to_string()),
            Some("flowering_azalea_leaves[persistent=true]".to_string()),
        ),
        Some("azalea_leaves") => (
            Some("oak_leaves[persistent=true]".to_string()),
            Some("flowering_azalea_leaves[persistent=true]".to_string()),
        ),
        Some("jungle_leaves") | Some("mangrove_leaves") => (
            Some("oak_leaves[persistent=true]".to_string()),
            Some("azalea_leaves[persistent=true]".to_string()),
        ),
        Some("pale_oak_leaves") => (
            Some("pale_oak_leaves[persistent=true]".to_string()),
            Some("birch_leaves[persistent=true]".to_string()),
        ),
        _ => (None, None),
    };
    let lm_spec = custom_leaf.clone().unwrap_or_else(|| d_lm.to_string());
    let la_spec = args
        .get("leaves_alt")
        .and_then(|v| v.as_str())
        .map(ensure_persistent_leaf)
        .or(auto_alt)
        .or_else(|| custom_leaf.clone())
        .unwrap_or_else(|| d_la.to_string());
    let lh_spec = args
        .get("leaves_highlight")
        .and_then(|v| v.as_str())
        .map(ensure_persistent_leaf)
        .or(auto_hi)
        .or(custom_leaf)
        .unwrap_or_else(|| d_lh.to_string());

    let mut g = |s: &str| -> u16 {
        if s == "air" || s.is_empty() {
            0
        } else {
            world.palette.get_or_insert(s)
        }
    };

    TreePalette {
        wood: g(&wood_spec),
        twig: g(d_twig),
        leaf_main: g(&lm_spec),
        leaf_alt: g(&la_spec),
        leaf_hi: g(&lh_spec),
        litter_a: g(d_lit_a),
        litter_b: g(d_lit_b),
        moss_block: g("moss_block"),
        moss_carpet: g("moss_carpet"),
        hanging_a: g(d_hang_a),
        hanging_b: g(d_hang_b),
        snow: g("snow[layers=1]"),
    }
}

/// Draw a smooth, organic, 6-connected tapered 3D Bezier wood limb (zero diagonal floating wood!).
pub(super) struct WoodCurve {
    pub(super) p0: Vec3,
    pub(super) pc: Vec3,
    pub(super) p1: Vec3,
    pub(super) r0: f32,
    pub(super) r1: f32,
}

pub(super) fn draw_wood_curve(
    world: &mut World,
    curve: WoodCurve,
    wood_id: u16,
    twig_id: u16,
    wood_cells: &mut HashSet<(i32, i32, i32)>,
) -> usize {
    let WoodCurve { p0, pc, p1, r0, r1 } = curve;
    let approx_len = (p0.dist(pc) + pc.dist(p1)).max(1.0);
    let steps = (approx_len * 3.0).ceil() as i32;
    let mut placed = 0usize;
    let mut prev: Option<(i32, i32, i32)> = None;

    for i in 0..=steps {
        let t = i as f32 / steps.max(1) as f32;
        let pt = Vec3::quad_bezier(p0, pc, p1, t);
        let r = lerp(r0, r1, t);
        let ix = pt.x.round() as i32;
        let iy = pt.y.round() as i32;
        let iz = pt.z.round() as i32;

        // Guarantee 6-connected core spine between consecutive samples so diagonal branches NEVER float!
        if let Some((px, py, pz)) = prev {
            let mut cx = px;
            let mut cy = py;
            let mut cz = pz;
            while cx != ix || cy != iy || cz != iz {
                if cx != ix {
                    cx += (ix - cx).signum();
                } else if cy != iy {
                    cy += (iy - cy).signum();
                } else if cz != iz {
                    cz += (iz - cz).signum();
                }
                if cy >= world.min_y_limit && cy <= world.max_y_limit {
                    // Keep trunks and main boughs continuous solid `*_wood`; only taper outer twig tips (`t > 0.78`) to fence!
                    let blk = if r < 0.43 && twig_id != 0 && t > 0.78 && r0 < 0.55 {
                        twig_id
                    } else {
                        wood_id
                    };
                    world.set_id(cx, cy, cz, blk);
                    wood_cells.insert((cx, cy, cz));
                    placed += 1;
                }
            }
        }
        prev = Some((ix, iy, iz));

        if r <= 0.55 {
            if iy >= world.min_y_limit && iy <= world.max_y_limit {
                let blk = if r < 0.43 && twig_id != 0 && t > 0.78 && r0 < 0.55 {
                    twig_id
                } else {
                    wood_id
                };
                world.set_id(ix, iy, iz, blk);
                wood_cells.insert((ix, iy, iz));
                placed += 1;
            }
        } else {
            let ri = r.ceil() as i32;
            for dx in -ri..=ri {
                for dy in -ri..=ri {
                    for dz in -ri..=ri {
                        let d2 = (dx * dx + dy * dy + dz * dz) as f32;
                        if d2 <= r * r {
                            let wy = iy + dy;
                            if wy >= world.min_y_limit && wy <= world.max_y_limit {
                                world.set_id(ix + dx, wy, iz + dz, wood_id);
                                wood_cells.insert((ix + dx, wy, iz + dz));
                                placed += 1;
                            }
                        }
                    }
                }
            }
        }
    }
    placed
}

/// Sculpt an airy, layered, noise-organic foliage cloud pad (never a dense lollipop sphere!).
/// Returns number of leaf blocks placed and updates `(min_x, max_x, min_z, max_z)` drip-line bounds.
pub(super) struct FoliagePadSpec {
    pub(super) center: [f32; 3],
    pub(super) radii: [f32; 3],
    pub(super) porosity: f32,
    pub(super) flat_underside: bool,
    pub(super) snow_cap: bool,
    pub(super) seed: u32,
}

pub(super) fn place_foliage_pad(
    world: &mut World,
    spec: FoliagePadSpec,
    pal: &TreePalette,
    wood_cells: &HashSet<(i32, i32, i32)>,
    drip_bounds: &mut [i32; 4],
) -> usize {
    let [cx, cy, cz] = spec.center;
    let [rx, ry, rz] = spec.radii;
    let FoliagePadSpec {
        porosity,
        flat_underside,
        snow_cap,
        seed,
        ..
    } = spec;
    if pal.leaf_main == 0 {
        return 0;
    }
    let rx = rx.max(1.2);
    let ry = ry.max(0.9);
    let rz = rz.max(1.2);
    let ix0 = (cx - rx - 1.0).floor() as i32;
    let ix1 = (cx + rx + 1.0).ceil() as i32;
    let iy0 = (cy - ry - 1.0).floor() as i32;
    let iy1 = (cy + ry + 1.0).ceil() as i32;
    let iz0 = (cz - rz - 1.0).floor() as i32;
    let iz1 = (cz + rz + 1.0).ceil() as i32;

    let mut candidates: std::collections::HashMap<(i32, i32, i32), u16> =
        std::collections::HashMap::new();
    for wx in ix0..=ix1 {
        for wz in iz0..=iz1 {
            for wy in iy0..=iy1 {
                if wy < world.min_y_limit || wy > world.max_y_limit {
                    continue;
                }
                if wood_cells.contains(&(wx, wy, wz)) {
                    continue;
                }
                let nx = (wx as f32 - cx) / rx;
                let mut ny = (wy as f32 - cy) / ry;
                if flat_underside && ny < 0.0 {
                    // Sculpted bonsai/oriental flat crisp bottom silhouette!
                    ny *= 1.85;
                }
                let nz = (wz as f32 - cz) / rz;
                let radial = (nx * nx + ny * ny + nz * nz).sqrt();
                let n = noise3(wx as f32 * 0.42, wy as f32 * 0.55, wz as f32 * 0.42, seed);
                let eff = radial + (n - 0.5) * 0.44;
                if eff > 1.0 {
                    continue;
                }
                // Intentional dappled sunlight negative-space cutouts near outer fringe!
                let h = hash3(wx, wy, wz, seed.wrapping_add(57));
                if eff > 0.68 && h < porosity {
                    continue;
                }
                // Height-graded multi-tone botanical palette: shaded bottom -> lush core -> sunlit crown highlight
                let blk = if ny > 0.34 && h < 0.38 {
                    pal.leaf_hi
                } else if (ny < -0.15 && h < 0.45) || h < 0.22 {
                    pal.leaf_alt
                } else {
                    pal.leaf_main
                };
                if world.get_id(wx, wy, wz) == 0 {
                    candidates.insert((wx, wy, wz), blk);
                }
            }
        }
    }
    if candidates.is_empty() {
        return 0;
    }

    // Keep only leaves 6-connected to tree wood / existing canopy so outer porosity never orphans a floating leaf!
    let dirs = [
        (1, 0, 0),
        (-1, 0, 0),
        (0, 1, 0),
        (0, -1, 0),
        (0, 0, 1),
        (0, 0, -1),
    ];
    let mut anchored: HashSet<(i32, i32, i32)> = HashSet::with_capacity(candidates.len());
    let mut queue: std::collections::VecDeque<(i32, i32, i32)> = std::collections::VecDeque::new();
    for &(wx, wy, wz) in candidates.keys() {
        let touches_anchor = dirs.iter().any(|&(dx, dy, dz)| {
            let np = (wx + dx, wy + dy, wz + dz);
            wood_cells.contains(&np) || world.get_id(np.0, np.1, np.2) != 0
        });
        if touches_anchor && anchored.insert((wx, wy, wz)) {
            queue.push_back((wx, wy, wz));
        }
    }
    if queue.is_empty() {
        // Fallback when pad sits slightly above a bough tip: keep only the single main connected component closest to center
        if let Some(&seed_pos) = candidates.keys().min_by(|a, b| {
            let da =
                (a.0 as f32 - cx).powi(2) + (a.1 as f32 - cy).powi(2) + (a.2 as f32 - cz).powi(2);
            let db =
                (b.0 as f32 - cx).powi(2) + (b.1 as f32 - cy).powi(2) + (b.2 as f32 - cz).powi(2);
            da.total_cmp(&db)
        }) {
            anchored.insert(seed_pos);
            queue.push_back(seed_pos);
        }
    }
    while let Some((wx, wy, wz)) = queue.pop_front() {
        for &(dx, dy, dz) in &dirs {
            let np = (wx + dx, wy + dy, wz + dz);
            if candidates.contains_key(&np) && anchored.insert(np) {
                queue.push_back(np);
            }
        }
    }

    let mut placed = 0usize;
    let mut col_top: std::collections::HashMap<(i32, i32), i32> = std::collections::HashMap::new();
    for pos in anchored {
        if let Some(&blk) = candidates.get(&pos) {
            let (wx, wy, wz) = pos;
            world.set_id(wx, wy, wz, blk);
            placed += 1;
            col_top
                .entry((wx, wz))
                .and_modify(|prev| *prev = (*prev).max(wy))
                .or_insert(wy);
            drip_bounds[0] = drip_bounds[0].min(wx);
            drip_bounds[1] = drip_bounds[1].max(wx);
            drip_bounds[2] = drip_bounds[2].min(wz);
            drip_bounds[3] = drip_bounds[3].max(wz);
        }
    }
    if snow_cap {
        for ((wx, wz), ty) in col_top {
            if ty < world.max_y_limit
                && world.get_id(wx, ty + 1, wz) == 0
                && hash2(wx, wz, seed.wrapping_add(991)) < 0.72
            {
                world.set_id(wx, ty + 1, wz, pal.snow);
            }
        }
    }
    placed
}

/// Scatter organic fallen petals, autumn leaves, or mossy understory beneath a tree's drip line.
pub(super) fn scatter_ground_litter(
    world: &mut World,
    origin: [i32; 3],
    drip: [i32; 4],
    density: f32,
    pal: &TreePalette,
    seed: u32,
) -> usize {
    let [cx, y_base, cz] = origin;
    if pal.litter_a == 0 || drip[0] > drip[1] || drip[2] > drip[3] {
        return 0;
    }
    let rx = ((drip[1] - drip[0]).max(4) as f32 * 0.55).clamp(2.5, 11.0);
    let rz = ((drip[3] - drip[2]).max(4) as f32 * 0.55).clamp(2.5, 11.0);
    let mx = (drip[0] + drip[1]) / 2;
    let mz = (drip[2] + drip[3]) / 2;
    let mut placed = 0usize;

    for wx in (drip[0] - 1)..=(drip[1] + 1) {
        for wz in (drip[2] - 1)..=(drip[3] + 1) {
            if (wx - cx).abs() <= 1 && (wz - cz).abs() <= 1 {
                continue;
            }
            let d = (((wx - mx) as f32 / rx).powi(2) + ((wz - mz) as f32 / rz).powi(2)).sqrt();
            if d > 1.15 {
                continue;
            }
            let h = hash2(wx, wz, seed.wrapping_add(733));
            let prob = density * (1.18 - d).clamp(0.0, 1.0);
            if h >= prob {
                continue;
            }
            // Find local terrain surface near tree base (never place litter up on the canopy itself!)
            let mut surf_y: Option<i32> = None;
            for wy in
                ((y_base - 4).max(world.min_y_limit)..=(y_base + 3).min(world.max_y_limit)).rev()
            {
                let id = world.get_id(wx, wy, wz);
                if id != 0 {
                    let bn = world.palette.vis(id).base_name.as_str();
                    if matches!(
                        bn,
                        "grass_block"
                            | "dirt"
                            | "podzol"
                            | "coarse_dirt"
                            | "moss_block"
                            | "rooted_dirt"
                            | "sand"
                            | "stone"
                    ) {
                        surf_y = Some(wy);
                    }
                    break;
                }
            }
            if let Some(sy) = surf_y
                && sy < world.max_y_limit
                && world.get_id(wx, sy + 1, wz) == 0
            {
                let blk = if h < prob * 0.65 {
                    pal.litter_a
                } else {
                    pal.litter_b
                };
                if blk != 0 {
                    world.set_id(wx, sy + 1, wz, blk);
                    placed += 1;
                }
            }
        }
    }
    placed
}

/// Build an organic swaying Bamboo Grove cluster (`kind="tree", species="bamboo_grove"`).
pub(super) fn build_bamboo_grove(
    world: &mut World,
    cx: i32,
    y0: i32,
    cz: i32,
    h: i32,
    radius: i32,
    seed: u32,
) -> Value {
    let stalk_plain = world
        .palette
        .get_or_insert("bamboo[age=1,leaves=none,stage=0]");
    let stalk_small = world
        .palette
        .get_or_insert("bamboo[age=1,leaves=small,stage=0]");
    let stalk_large = world
        .palette
        .get_or_insert("bamboo[age=1,leaves=large,stage=0]");
    let podzol = world.palette.get_or_insert("podzol");
    let moss = world.palette.get_or_insert("moss_block");
    let moss_carp = world.palette.get_or_insert("moss_carpet");
    let fern = world.palette.get_or_insert("fern");
    let mossy_cob = world.palette.get_or_insert("mossy_cobblestone");

    let r = radius.clamp(2, 9);
    let mut culms = 0usize;
    let mut blocks = 0usize;

    // Mossy bamboo grove soil floor
    for dx in -r..=r {
        for dz in -r..=r {
            let d = ((dx * dx + dz * dz) as f32).sqrt();
            if d > r as f32 + 0.4 {
                continue;
            }
            let wx = cx + dx;
            let wz = cz + dz;
            let sy = terrain_ground_y(world, wx, wz);
            if (sy - (y0 - 1)).abs() > 4 {
                continue;
            }
            let surf_bn = world
                .palette
                .vis(world.get_id(wx, sy, wz))
                .base_name
                .clone();
            if matches!(
                surf_bn.as_str(),
                "grass_block" | "dirt" | "podzol" | "moss_block"
            ) {
                let n = hash2(wx, wz, seed.wrapping_add(19));
                if n < 0.42 {
                    world.set_id(wx, sy, wz, podzol);
                } else if n < 0.65 {
                    world.set_id(wx, sy, wz, moss);
                }
                if world.get_id(wx, sy + 1, wz) == 0 {
                    let h2 = hash2(wx, wz, seed.wrapping_add(71));
                    let culm_prob = (0.34 * (1.0 - d / (r as f32 + 1.5))).max(0.08);
                    if h2 < culm_prob && (wx + wz).rem_euclid(2) == 0 {
                        let ch = (h as f32 * (0.55 + 0.55 * hash2(wx, wz, seed.wrapping_add(131))))
                            .round() as i32;
                        let ch = ch.clamp(4, 15);
                        for dy in 1..=ch {
                            if sy + dy > world.max_y_limit {
                                break;
                            }
                            let blk = if dy >= ch - 1 {
                                stalk_large
                            } else if dy >= ch - 3 {
                                stalk_small
                            } else {
                                stalk_plain
                            };
                            world.set_id(wx, sy + dy, wz, blk);
                            blocks += 1;
                        }
                        culms += 1;
                    } else if h2 > 0.86 {
                        world.set_id(wx, sy + 1, wz, fern);
                        blocks += 1;
                    } else if h2 > 0.72 {
                        world.set_id(wx, sy + 1, wz, moss_carp);
                        blocks += 1;
                    } else if h2 > 0.67 && d > 1.5 {
                        world.set_id(wx, sy + 1, wz, mossy_cob);
                        blocks += 1;
                    }
                }
            }
        }
    }

    // Guarantee at least 6 lush stalks even on compact flat pads
    if culms < 6 {
        for &(dx, dz) in &[(0, 0), (1, 1), (-1, 1), (1, -1), (-1, -1), (2, 0), (0, -2)] {
            let wx = cx + dx;
            let wz = cz + dz;
            if world.get_id(wx, y0, wz) == 0 {
                let ch = (h - (dx.abs() + dz.abs())).clamp(5, 13);
                for dy in 0..ch {
                    let blk = if dy >= ch - 2 {
                        stalk_large
                    } else if dy >= ch - 4 {
                        stalk_small
                    } else {
                        stalk_plain
                    };
                    world.set_id(wx, y0 + dy, wz, blk);
                    blocks += 1;
                }
                culms += 1;
            }
        }
    }

    json!({
        "kind": "custom_tree",
        "species": "bamboo_grove",
        "origin": [cx, y0, cz],
        "culms": culms,
        "blocks_placed": blocks
    })
}

/// Find true ground/water Y under overhanging tree canopies (skips leaves, logs, wood, fences, plants!).
pub(super) fn terrain_ground_y(world: &World, x: i32, z: i32) -> i32 {
    let top = world.surface_y(x, z, None);
    for wy in (world.min_y_limit..=top).rev() {
        let id = world.get_id(x, wy, z);
        if id == 0 {
            continue;
        }
        let bn = world.palette.vis(id).base_name.as_str();
        let is_canopy_or_decor = bn.ends_with("_leaves")
            || bn.ends_with("_wood")
            || bn.ends_with("_log")
            || bn.ends_with("_fence")
            || bn.ends_with("_carpet")
            || bn.ends_with("_stained_glass")
            || bn.ends_with("_stained_glass_pane")
            || matches!(
                bn,
                "vine"
                    | "cave_vines"
                    | "pale_hanging_moss"
                    | "short_grass"
                    | "tall_grass"
                    | "fern"
                    | "pink_petals"
                    | "lily_pad"
                    | "sugar_cane"
                    | "bamboo"
                    | "lantern"
                    | "nether_wart_block"
                    | "yellow_terracotta"
                    | "orange_terracotta"
                    | "snow"
            );
        if !is_canopy_or_decor {
            return wy;
        }
    }
    top
}

/// Ground downward cleanly onto real slope/terrain without hanging spider-legs into open void.
pub(super) fn ground_onto_terrain(
    world: &mut World,
    x: i32,
    y_start: i32,
    z: i32,
    blk: u16,
    max_depth: i32,
) {
    let mut found_solid = None;
    for dy in 1..=max_depth {
        let wy = y_start - dy;
        if wy < world.min_y_limit {
            break;
        }
        if world.get_id(x, wy, z) != 0 {
            found_solid = Some(wy);
            break;
        }
    }
    if let Some(sy) = found_solid {
        for wy in (sy + 1)..=y_start {
            if world.get_id(x, wy, z) == 0 {
                world.set_id(x, wy, z, blk);
            }
        }
    }
}
