use super::airtight::is_terrain_or_foliage;
use crate::palette::BlockShape;
use crate::world::World;
use std::collections::HashSet;

// ============================================================================
// MC Block Attachment & Gravity Semantics for `audit_floating`
// ============================================================================

/// Minecraft physical attachment & gravity dependency rules used to augment
/// 6-neighbor BFS floating detection with authentic MC support semantics.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockAttachmentRule {
    /// Gravity-affected blocks (sand, gravel, concrete_powder, anvil, dragon_egg)
    /// require a non-air, non-fluid block directly underneath `(x, y - 1, z)`.
    GravitySupportBelow,
    /// Standing floor-mounted blocks (torches, standing lanterns, standing banners/signs,
    /// carpets, candles, flower pots, rails, pressure plates) require solid top support below.
    StandingFloorSupport,
    /// Ceiling-hung blocks (`lantern[hanging=true]`, hanging signs, spore blossom, hanging roots)
    /// require a non-air, non-fluid support directly above `(x, y + 1, z)`.
    HangingCeilingSupport,
    /// Chains require support along their axis (`axis=y` -> above or below; `axis=x` -> `x±1`; `axis=z` -> `z±1`).
    ChainAttachment,
    /// Wall-mounted blocks (`wall_torch`, `*_wall_banner`, `*_wall_sign`, `ladder`, `tripwire_hook`,
    /// `lever`, `*_button`) require solid backing in the opposite direction of `facing` (or `face=floor|ceiling`).
    WallMountedFacing,
    /// Water-surface blocks (`lily_pad`, `frogspawn`) require `water`, `*ice`, or a `waterlogged=true` block directly below.
    WaterSurfaceSupport,
    /// Underwater aquatic flora (`kelp`, `kelp_plant`, `seagrass`, `tall_seagrass`, `sea_pickle`, corals).
    AquaticSubmergedSupport,
    /// Climbing/hanging vines & surface lichens (`vine`, `cave_vines*`, `twisting_vines*`, `glow_lichen`, `sculk_vein`).
    VineAttachment,
}

impl BlockAttachmentRule {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::GravitySupportBelow => "gravity_support_below",
            Self::StandingFloorSupport => "standing_floor_support",
            Self::HangingCeilingSupport => "hanging_ceiling_support",
            Self::ChainAttachment => "chain_attachment",
            Self::WallMountedFacing => "wall_mounted_facing",
            Self::WaterSurfaceSupport => "water_surface_support",
            Self::AquaticSubmergedSupport => "aquatic_submerged_support",
            Self::VineAttachment => "vine_attachment",
        }
    }
}

#[derive(Debug, Clone)]
pub struct AttachmentViolation {
    pub pos: [i32; 3],
    pub block: String,
    pub rule: BlockAttachmentRule,
    pub expected_support: [i32; 3],
    pub reason: String,
}

#[derive(Debug, Clone, Default)]
pub struct AttachmentAuditReport {
    pub violations: Vec<AttachmentViolation>,
    pub gravity_violations: usize,
    pub attachment_violations: usize,
}

#[inline]
fn spec_prop<'a>(spec: &'a str, key: &str) -> Option<&'a str> {
    let start = spec.find('[')?;
    let inner = spec[start + 1..].trim_end_matches(']');
    for kv in inner.split(',') {
        if let Some(eq) = kv.find('=')
            && kv[..eq].trim() == key
        {
            return Some(kv[eq + 1..].trim());
        }
    }
    None
}

#[inline]
fn facing_back_offset(facing: &str) -> (i32, i32) {
    match facing {
        "north" => (0, 1),
        "south" => (0, -1),
        "west" => (1, 0),
        "east" => (-1, 0),
        _ => (0, 1),
    }
}

/// Classify a Minecraft block's physical gravity / attachment rule from its canonical base name and state spec.
pub fn classify_attachment_rule(base_name: &str, full_spec: &str) -> Option<BlockAttachmentRule> {
    // 1. Gravity blocks
    if matches!(
        base_name,
        "sand"
            | "red_sand"
            | "gravel"
            | "anvil"
            | "chipped_anvil"
            | "damaged_anvil"
            | "dragon_egg"
            | "suspicious_sand"
            | "suspicious_gravel"
    ) || base_name.ends_with("_concrete_powder")
    {
        return Some(BlockAttachmentRule::GravitySupportBelow);
    }

    // 2. Chains (axis-aware support)
    if base_name == "chain" || base_name == "iron_chain" || base_name.ends_with("_chain") {
        return Some(BlockAttachmentRule::ChainAttachment);
    }

    // 3. Lanterns (hanging vs standing)
    if base_name == "lantern" || base_name == "soul_lantern" || base_name.ends_with("_lantern") {
        if spec_prop(full_spec, "hanging") == Some("true") {
            return Some(BlockAttachmentRule::HangingCeilingSupport);
        }
        return Some(BlockAttachmentRule::StandingFloorSupport);
    }

    // 4. Wall-mounted blocks (torches, banners, signs, ladders, levers, buttons, tripwire hooks)
    if matches!(
        base_name,
        "wall_torch"
            | "soul_wall_torch"
            | "redstone_wall_torch"
            | "copper_wall_torch"
            | "ladder"
            | "tripwire_hook"
    ) || base_name.ends_with("_wall_banner")
        || base_name.ends_with("_wall_sign")
        || base_name.ends_with("_wall_hanging_sign")
        || base_name == "lever"
        || base_name.ends_with("_button")
    {
        return Some(BlockAttachmentRule::WallMountedFacing);
    }

    // 5. Water-surface blocks (lily pads, frogspawn)
    if matches!(base_name, "lily_pad" | "frogspawn") {
        return Some(BlockAttachmentRule::WaterSurfaceSupport);
    }

    // 6. Aquatic submerged flora (kelp, seagrass, sea pickles, corals)
    if matches!(
        base_name,
        "kelp" | "kelp_plant" | "seagrass" | "tall_seagrass" | "sea_pickle"
    ) || (base_name.ends_with("_coral") && !base_name.ends_with("_coral_block"))
        || base_name.ends_with("_coral_fan")
        || base_name.ends_with("_coral_wall_fan")
    {
        return Some(BlockAttachmentRule::AquaticSubmergedSupport);
    }

    // 7. Vines & surface lichens (climbing, hanging, twisting)
    if matches!(
        base_name,
        "vine"
            | "glow_lichen"
            | "sculk_vein"
            | "cave_vines"
            | "cave_vines_plant"
            | "twisting_vines"
            | "twisting_vines_plant"
    ) {
        return Some(BlockAttachmentRule::VineAttachment);
    }

    // 8. Ceiling-hung decorative/nature blocks
    if base_name.ends_with("_hanging_sign")
        || matches!(
            base_name,
            "hanging_roots" | "spore_blossom" | "weeping_vines" | "weeping_vines_plant"
        )
    {
        return Some(BlockAttachmentRule::HangingCeilingSupport);
    }

    // 9. Standing floor-dependent blocks (torches, banners, signs, carpets, candles, pots, plates, rails)
    if matches!(
        base_name,
        "torch"
            | "soul_torch"
            | "redstone_torch"
            | "copper_torch"
            | "flower_pot"
            | "candle"
            | "rail"
            | "powered_rail"
            | "detector_rail"
            | "activator_rail"
    ) || base_name.starts_with("potted_")
        || base_name.ends_with("_banner")
        || base_name.ends_with("_sign")
        || base_name.ends_with("_carpet")
        || base_name.ends_with("_candle")
        || base_name.ends_with("_pressure_plate")
    {
        return Some(BlockAttachmentRule::StandingFloorSupport);
    }

    None
}

#[inline]
fn is_water_or_ice_block(world: &World, x: i32, y: i32, z: i32) -> bool {
    let id = world.get_id(x, y, z);
    if id == 0 {
        return false;
    }
    let vis = world.palette.vis(id);
    vis.is_water
        || vis.is_waterlogged
        || matches!(
            vis.base_name.as_str(),
            "ice" | "packed_ice" | "blue_ice" | "frosted_ice"
        )
}

/// True if `(x, y, z)` rests on a grounded water body or ice surface (walking down through water
/// up to 64 blocks to confirm the water rests on solid bed / query boundary rather than floating in sky).
pub fn is_water_or_ice_grounded_support(
    world: &World,
    x: i32,
    y: i32,
    z: i32,
    min_y_bound: i32,
) -> bool {
    if !is_water_or_ice_block(world, x, y - 1, z) {
        return false;
    }
    let mut cy = y - 1;
    for _ in 0..64 {
        if cy <= min_y_bound || cy <= world.min_y_limit {
            return true;
        }
        let id = world.get_id(x, cy, z);
        if id == 0 {
            return false;
        }
        let vis = world.palette.vis(id);
        if !vis.is_water {
            return true;
        }
        cy -= 1;
    }
    true
}

#[inline]
fn is_non_fluid_block(world: &World, x: i32, y: i32, z: i32) -> bool {
    let id = world.get_id(x, y, z);
    if id == 0 {
        return false;
    }
    let vis = world.palette.vis(id);
    !vis.is_water && vis.base_name != "lava"
}

#[inline]
fn has_solid_top_surface(world: &World, x: i32, y: i32, z: i32) -> bool {
    let id = world.get_id(x, y, z);
    if id == 0 {
        return false;
    }
    let vis = world.palette.vis(id);
    if vis.is_water || vis.base_name == "lava" {
        return false;
    }
    // Bottom-only slab leaves top half empty; standing decor placed above it floats visually by 0.5 blocks!
    if vis.shape == BlockShape::SlabBottom {
        return false;
    }
    // Thin non-supporting items (torches, banners, carpets, vines) cannot support standing blocks above them
    let bn = vis.base_name.as_str();
    !(bn.contains("torch") || bn.contains("banner") || bn.ends_with("_carpet") || bn == "vine")
}

/// Evaluate whether a single block at `(x, y, z)` violates its `BlockAttachmentRule`.
pub fn check_block_attachment(
    world: &World,
    x: i32,
    y: i32,
    z: i32,
) -> Option<AttachmentViolation> {
    let id = world.get_id(x, y, z);
    if id == 0 {
        return None;
    }
    let vis = world.palette.vis(id);
    let bn = vis.base_name.as_str();
    let spec = vis.full_spec.as_str();
    let rule = classify_attachment_rule(bn, spec)?;

    match rule {
        BlockAttachmentRule::GravitySupportBelow => {
            if y <= world.min_y_limit || is_non_fluid_block(world, x, y - 1, z) {
                return None;
            }
            Some(AttachmentViolation {
                pos: [x, y, z],
                block: spec.to_string(),
                rule,
                expected_support: [x, y - 1, z],
                reason: format!(
                    "Gravity block '{}' has no support underneath at ({},{},{})",
                    bn,
                    x,
                    y - 1,
                    z
                ),
            })
        }
        BlockAttachmentRule::StandingFloorSupport => {
            // In vanilla Minecraft, standing signs and banners can mount on ANY non-fluid block
            // (slabs, stairs, fences, walls, trapdoors, other signs, etc.).
            let supported = if y <= world.min_y_limit {
                true
            } else if bn.ends_with("_sign") || bn.ends_with("_banner") {
                is_non_fluid_block(world, x, y - 1, z)
            } else {
                has_solid_top_surface(world, x, y - 1, z)
            };
            if supported {
                return None;
            }
            Some(AttachmentViolation {
                pos: [x, y, z],
                block: spec.to_string(),
                rule,
                expected_support: [x, y - 1, z],
                reason: format!(
                    "Standing '{}' lacks solid top-face support below at ({},{},{})",
                    bn,
                    x,
                    y - 1,
                    z
                ),
            })
        }
        BlockAttachmentRule::HangingCeilingSupport => {
            if is_non_fluid_block(world, x, y + 1, z) {
                return None;
            }
            Some(AttachmentViolation {
                pos: [x, y, z],
                block: spec.to_string(),
                rule,
                expected_support: [x, y + 1, z],
                reason: format!(
                    "Hanging '{}' lacks ceiling/chain support above at ({},{},{})",
                    bn,
                    x,
                    y + 1,
                    z
                ),
            })
        }
        BlockAttachmentRule::ChainAttachment => {
            let axis = spec_prop(spec, "axis").unwrap_or("y");
            let supported = match axis {
                "x" => {
                    is_non_fluid_block(world, x - 1, y, z) || is_non_fluid_block(world, x + 1, y, z)
                }
                "z" => {
                    is_non_fluid_block(world, x, y, z - 1) || is_non_fluid_block(world, x, y, z + 1)
                }
                _ => {
                    is_non_fluid_block(world, x, y + 1, z) || is_non_fluid_block(world, x, y - 1, z)
                }
            };
            if supported {
                return None;
            }
            let exp = match axis {
                "x" => [x - 1, y, z],
                "z" => [x, y, z - 1],
                _ => [x, y + 1, z],
            };
            Some(AttachmentViolation {
                pos: [x, y, z],
                block: spec.to_string(),
                rule,
                expected_support: exp,
                reason: format!(
                    "Chain (axis={}) has no axial anchor block along its axis",
                    axis
                ),
            })
        }
        BlockAttachmentRule::WallMountedFacing => {
            // Levers and buttons may specify face=floor or face=ceiling in addition to face=wall
            if bn == "lever" || bn.ends_with("_button") {
                match spec_prop(spec, "face") {
                    Some("floor") => {
                        if y <= world.min_y_limit || has_solid_top_surface(world, x, y - 1, z) {
                            return None;
                        }
                        return Some(AttachmentViolation {
                            pos: [x, y, z],
                            block: spec.to_string(),
                            rule,
                            expected_support: [x, y - 1, z],
                            reason: format!(
                                "Floor-mounted '{}' lacks support below at ({},{},{})",
                                bn,
                                x,
                                y - 1,
                                z
                            ),
                        });
                    }
                    Some("ceiling") => {
                        if is_non_fluid_block(world, x, y + 1, z) {
                            return None;
                        }
                        return Some(AttachmentViolation {
                            pos: [x, y, z],
                            block: spec.to_string(),
                            rule,
                            expected_support: [x, y + 1, z],
                            reason: format!(
                                "Ceiling-mounted '{}' lacks support above at ({},{},{})",
                                bn,
                                x,
                                y + 1,
                                z
                            ),
                        });
                    }
                    _ => {}
                }
            }
            // Wall hanging signs hang from side blocks perpendicular to facing (left OR right) or above
            if bn.ends_with("_wall_hanging_sign") {
                let facing = spec_prop(spec, "facing").unwrap_or("north");
                let ok = match facing {
                    "north" | "south" => {
                        is_non_fluid_block(world, x - 1, y, z)
                            || is_non_fluid_block(world, x + 1, y, z)
                            || is_non_fluid_block(world, x, y + 1, z)
                    }
                    _ => {
                        is_non_fluid_block(world, x, y, z - 1)
                            || is_non_fluid_block(world, x, y, z + 1)
                            || is_non_fluid_block(world, x, y + 1, z)
                    }
                };
                if ok {
                    return None;
                }
                return Some(AttachmentViolation {
                    pos: [x, y, z],
                    block: spec.to_string(),
                    rule,
                    expected_support: [x, y + 1, z],
                    reason: format!(
                        "Wall hanging sign '{}' lacks side bar or ceiling support",
                        bn
                    ),
                });
            }
            let explicit_facing = spec_prop(spec, "facing");
            if let Some(facing) = explicit_facing {
                let (bx, bz) = facing_back_offset(facing);
                if is_non_fluid_block(world, x + bx, y, z + bz) {
                    return None;
                }
                return Some(AttachmentViolation {
                    pos: [x, y, z],
                    block: spec.to_string(),
                    rule,
                    expected_support: [x + bx, y, z + bz],
                    reason: format!(
                        "Wall-mounted '{}' [facing={}] lacks backing support at ({},{},{})",
                        bn,
                        facing,
                        x + bx,
                        y,
                        z + bz
                    ),
                });
            }
            // If no explicit `facing=` was specified, allow any horizontal solid backing for wall signs/banners/ladders
            if bn.ends_with("_wall_sign") || bn.ends_with("_wall_banner") || bn == "ladder" {
                let any_horiz = is_non_fluid_block(world, x + 1, y, z)
                    || is_non_fluid_block(world, x - 1, y, z)
                    || is_non_fluid_block(world, x, y, z + 1)
                    || is_non_fluid_block(world, x, y, z - 1);
                if any_horiz {
                    return None;
                }
            }
            let (bx, bz) = facing_back_offset("north");
            if is_non_fluid_block(world, x + bx, y, z + bz) {
                return None;
            }
            Some(AttachmentViolation {
                pos: [x, y, z],
                block: spec.to_string(),
                rule,
                expected_support: [x + bx, y, z + bz],
                reason: format!(
                    "Wall-mounted '{}' [facing=north] lacks backing support at ({},{},{})",
                    bn,
                    x + bx,
                    y,
                    z + bz
                ),
            })
        }
        BlockAttachmentRule::WaterSurfaceSupport => {
            if y <= world.min_y_limit || is_water_or_ice_block(world, x, y - 1, z) {
                return None;
            }
            Some(AttachmentViolation {
                pos: [x, y, z],
                block: spec.to_string(),
                rule,
                expected_support: [x, y - 1, z],
                reason: format!(
                    "Water-surface '{}' requires water/ice underneath at ({},{},{})",
                    bn,
                    x,
                    y - 1,
                    z
                ),
            })
        }
        BlockAttachmentRule::AquaticSubmergedSupport => {
            if bn.ends_with("_coral_wall_fan") {
                let has_side = is_non_fluid_block(world, x + 1, y, z)
                    || is_non_fluid_block(world, x - 1, y, z)
                    || is_non_fluid_block(world, x, y, z + 1)
                    || is_non_fluid_block(world, x, y, z - 1);
                if has_side {
                    return None;
                }
            } else if y <= world.min_y_limit || is_non_fluid_block(world, x, y - 1, z) {
                return None;
            }
            Some(AttachmentViolation {
                pos: [x, y, z],
                block: spec.to_string(),
                rule,
                expected_support: [x, y - 1, z],
                reason: format!(
                    "Aquatic '{}' lacks underwater floor/wall support at ({},{},{})",
                    bn,
                    x,
                    y - 1,
                    z
                ),
            })
        }
        BlockAttachmentRule::VineAttachment => {
            let ok = match bn {
                "cave_vines" | "cave_vines_plant" => is_non_fluid_block(world, x, y + 1, z),
                "twisting_vines" | "twisting_vines_plant" => {
                    y <= world.min_y_limit || is_non_fluid_block(world, x, y - 1, z)
                }
                "vine" => {
                    is_non_fluid_block(world, x, y + 1, z)
                        || is_non_fluid_block(world, x + 1, y, z)
                        || is_non_fluid_block(world, x - 1, y, z)
                        || is_non_fluid_block(world, x, y, z + 1)
                        || is_non_fluid_block(world, x, y, z - 1)
                }
                _ => {
                    // glow_lichen / sculk_vein can cling to any 6-neighbor surface
                    is_non_fluid_block(world, x, y + 1, z)
                        || is_non_fluid_block(world, x, y - 1, z)
                        || is_non_fluid_block(world, x + 1, y, z)
                        || is_non_fluid_block(world, x - 1, y, z)
                        || is_non_fluid_block(world, x, y, z + 1)
                        || is_non_fluid_block(world, x, y, z - 1)
                }
            };
            if ok {
                return None;
            }
            Some(AttachmentViolation {
                pos: [x, y, z],
                block: spec.to_string(),
                rule,
                expected_support: [x, y + 1, z],
                reason: format!(
                    "Vine/lichen '{}' has no adjacent surface or parent vine anchor",
                    bn
                ),
            })
        }
    }
}

/// Scan all blocks in `bounds` against Minecraft gravity & directional/hanging attachment rules.
pub fn audit_block_attachments(world: &World, bounds: [i32; 6]) -> AttachmentAuditReport {
    let [xa, ya, za, xb, yb, zb] = bounds;
    let cx0 = xa.div_euclid(16);
    let cx1 = xb.div_euclid(16);
    let cz0 = za.div_euclid(16);
    let cz1 = zb.div_euclid(16);
    let sy0 = ya.div_euclid(16);
    let sy1 = yb.div_euclid(16);

    let mut report = AttachmentAuditReport::default();
    const MAX_VIOLATION_SAMPLES: usize = 64;

    for (&(cx, cz), col) in &world.chunks {
        if cx < cx0 || cx > cx1 || cz < cz0 || cz > cz1 {
            continue;
        }
        let bx0 = cx * 16;
        let bz0 = cz * 16;
        for (&sy, sec) in col.sections.range(sy0..=sy1) {
            if sec.non_air == 0 {
                continue;
            }
            let by0 = sy * 16;
            for ly in 0..16 {
                let wy = by0 + ly as i32;
                if wy < ya || wy > yb {
                    continue;
                }
                for lz in 0..16 {
                    let wz = bz0 + lz as i32;
                    if wz < za || wz > zb {
                        continue;
                    }
                    for lx in 0..16 {
                        let wx = bx0 + lx as i32;
                        if wx < xa || wx > xb {
                            continue;
                        }
                        let gid = sec.get(lx, ly, lz);
                        if gid == 0 {
                            continue;
                        }
                        if let Some(v) = check_block_attachment(world, wx, wy, wz) {
                            if v.rule == BlockAttachmentRule::GravitySupportBelow {
                                report.gravity_violations += 1;
                            } else {
                                report.attachment_violations += 1;
                            }
                            if report.violations.len() < MAX_VIOLATION_SAMPLES {
                                report.violations.push(v);
                            }
                        }
                    }
                }
            }
        }
    }
    report
}

/// Exempt specific diagonal cantilevered eave ornaments (e.g. upturned East-Asian flying-eave
/// corner tips, finials, wind-bell brackets, diagonal corbel slabs/stairs/trapdoors/rods)
/// when a small detached 6-BFS cluster (`<= 4` voxels) consists purely of valid eave ornament
/// shapes AND makes diagonal 26-neighbor contact with a grounded roof/eave structural block
/// (never exempting gravity blocks or mid-air sky debris).
pub fn is_diagonal_eave_ornament_exempt(
    world: &World,
    members: &[(i32, i32, i32)],
    grounded_solids: &HashSet<(i32, i32, i32)>,
) -> bool {
    if members.is_empty() || members.len() > 4 {
        return false;
    }
    let mut has_diag_roof_anchor = false;
    for &(x, y, z) in members {
        let id = world.get_id(x, y, z);
        if id == 0 {
            return false;
        }
        let vis = world.palette.vis(id);
        let bn = vis.base_name.as_str();
        // Never exempt gravity blocks or invalid wall/ceiling-attached blocks!
        if matches!(
            classify_attachment_rule(bn, &vis.full_spec),
            Some(BlockAttachmentRule::GravitySupportBelow)
        ) {
            return false;
        }
        let allowed_ornament = matches!(
            vis.shape,
            BlockShape::SlabBottom
                | BlockShape::SlabTop
                | BlockShape::Stair { .. }
                | BlockShape::Trapdoor { .. }
                | BlockShape::FencePost
                | BlockShape::WallPost
                | BlockShape::EndRod { .. }
                | BlockShape::Lantern { .. }
                | BlockShape::ChainRod { .. }
                | BlockShape::PaneThin
        ) || matches!(bn, "lightning_rod" | "bell" | "amethyst_cluster")
            || bn.ends_with("_head")
            || bn.ends_with("_skull");
        if !allowed_ornament {
            return false;
        }

        // Check 26-neighbor diagonal contact with a grounded roof/architectural eave block
        // (excluding bare terrain/foliage and interior furnishings; a hanging lantern cannot
        // act as a bottom strut resting diagonally on a lower block `dy < 0` to hold up a floating slab!)
        let is_hanging_lantern = matches!(vis.shape, BlockShape::Lantern { .. })
            && vis.full_spec.contains("hanging=true");
        if !has_diag_roof_anchor {
            'diag: for dy in -1..=1 {
                if is_hanging_lantern && dy < 0 {
                    continue;
                }
                for dz in -1..=1 {
                    for dx in -1..=1 {
                        if dx == 0 && dy == 0 && dz == 0 {
                            continue;
                        }
                        let nx = x + dx;
                        let ny = y + dy;
                        let nz = z + dz;
                        if !grounded_solids.contains(&(nx, ny, nz)) {
                            continue;
                        }
                        let nid = world.get_id(nx, ny, nz);
                        if nid == 0 || is_terrain_or_foliage(world, nid) {
                            continue;
                        }
                        let nvis = world.palette.vis(nid);
                        let nbn = nvis.base_name.as_str();
                        let is_interior_furnishing = matches!(
                            nbn,
                            "bookshelf"
                                | "chiseled_bookshelf"
                                | "barrel"
                                | "chest"
                                | "trapped_chest"
                                | "ender_chest"
                                | "crafting_table"
                                | "lectern"
                                | "furnace"
                                | "blast_furnace"
                                | "smoker"
                                | "anvil"
                                | "chipped_anvil"
                                | "damaged_anvil"
                                | "cauldron"
                                | "water_cauldron"
                                | "composter"
                                | "loom"
                                | "smithing_table"
                                | "cartography_table"
                                | "fletching_table"
                                | "stonecutter"
                                | "grindstone"
                                | "enchanting_table"
                                | "brewing_stand"
                                | "jukebox"
                                | "note_block"
                                | "decorated_pot"
                                | "flower_pot"
                        ) || nbn.ends_with("_bed")
                            || nbn.ends_with("_carpet")
                            || nbn.ends_with("_shelf")
                            || nbn.starts_with("potted_");
                        if is_interior_furnishing {
                            continue;
                        }
                        // Anchor must be a roof/eave/beam element (stair, slab, trapdoor, wall, fence, or architectural full block)
                        let is_eave_anchor = matches!(
                            nvis.shape,
                            BlockShape::Stair { .. }
                                | BlockShape::SlabBottom
                                | BlockShape::SlabTop
                                | BlockShape::Trapdoor { .. }
                                | BlockShape::FencePost
                                | BlockShape::WallPost
                                | BlockShape::FullCube
                        );
                        if is_eave_anchor {
                            // Prefer diagonal roof/eave tip contact (either horizontal diagonal or sloped step)
                            if (dx != 0 && dz != 0) || (dy != 0 && (dx != 0 || dz != 0)) {
                                has_diag_roof_anchor = true;
                                break 'diag;
                            }
                        }
                    }
                }
            }
        }
    }
    has_diag_roof_anchor
}

/// Exempt small botanical canopy clusters (1..=8 leaves/vines/petals/azalea) that touch a grounded
/// tree leaf, wood trunk, log, branch, or moss voxel via 26-neighbor diagonal/edge adjacency so
/// procedural organic canopies are never falsely flagged as floating structural debris while
/// truly detached mid-air blocks (distance >= 2) are still caught!
pub fn is_diagonal_botanical_canopy_exempt(
    world: &World,
    members: &[(i32, i32, i32)],
    grounded_solids: &HashSet<(i32, i32, i32)>,
) -> bool {
    if members.is_empty() || members.len() > 8 {
        return false;
    }
    let mut has_diag_tree_anchor = false;
    for &(x, y, z) in members {
        let id = world.get_id(x, y, z);
        if id == 0 {
            return false;
        }
        let bn = world.palette.vis(id).base_name.as_str();
        let is_canopy_member = bn.ends_with("_leaves")
            || bn.ends_with("_vines")
            || bn.ends_with("_vines_plant")
            || matches!(
                bn,
                "azalea"
                    | "flowering_azalea"
                    | "vine"
                    | "moss_carpet"
                    | "pink_petals"
                    | "spore_blossom"
                    | "hanging_roots"
                    | "leaf_litter"
            );
        if !is_canopy_member {
            return false;
        }
        if !has_diag_tree_anchor {
            'diag: for dy in -1..=1 {
                for dz in -1..=1 {
                    for dx in -1..=1 {
                        if dx == 0 && dy == 0 && dz == 0 {
                            continue;
                        }
                        let (nx, ny, nz) = (x + dx, y + dy, z + dz);
                        if !grounded_solids.contains(&(nx, ny, nz)) {
                            continue;
                        }
                        let nid = world.get_id(nx, ny, nz);
                        if nid == 0 {
                            continue;
                        }
                        let nbn = world.palette.vis(nid).base_name.as_str();
                        let is_tree_anchor = nbn.ends_with("_leaves")
                            || nbn.ends_with("_wood")
                            || nbn.ends_with("_log")
                            || nbn.ends_with("_fence")
                            || nbn.ends_with("_vines")
                            || matches!(
                                nbn,
                                "azalea"
                                    | "flowering_azalea"
                                    | "moss_block"
                                    | "vine"
                                    | "nether_wart_block"
                                    | "warped_wart_block"
                                    | "bamboo"
                            );
                        if is_tree_anchor {
                            has_diag_tree_anchor = true;
                            break 'diag;
                        }
                    }
                }
            }
        }
    }
    has_diag_tree_anchor
}
