//! Clean-room native Rust Interior Topology, Player Walkability & Auto-Photography Engine for Ouranix.
//!
//! Operates directly on Ouranix's `World` + `Palette::vis` (supporting vanilla 1.20.1/1.21.1/1.21.11
//! AND NeoForge/Fabric/Forge Mod 3D blocks) to provide:
//!   1. Deterministic 3D interior room segmentation (exterior flood-fill + covered-shelter enclosure +
//!      doorway/archway-throat separation + floor-stratified room extraction).
//!   2. Real Minecraft `0.6 x 1.8` player walkability BFS (stairs/slabs <=1-block step-up/down with
//!      2-block headroom & stair-ceiling check, openable doors/gates, ladders/scaffolding, tall barriers).
//!   3. Actionable livability & structural defect auditing: unreachable/sealed rooms, doorway approach
//!      clearance & floor support, hollow vertical tower shafts, dark unlit rooms, bare unfurnished
//!      rooms, monochrome boxes, and unintended roof sky leaks.
//!   4. Guaranteed-unobstructed interior auto-cameras (max-clearance eye point + longest sightline
//!      diagonal shot) rendered through Ouranix's full GPU/CPU textured raytracer (`interior_rooms`
//!      multi-room contact board, single-room 360° N/E/S/W panorama, and terrain-stripped `underside`).

use crate::palette::{BlockShape, BlockVisual};
use crate::raycast::render_camera_png;
use crate::world::World;
use image::{ImageBuffer, Rgba};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet, VecDeque};
use std::io::Cursor;

/// Max grid cells analyzed in a single `audit_interior` pass (~128 x 128 x 128).
const MAX_GRID_CELLS: usize = 2_400_000;
/// Minimum floor cells for a space to qualify as a distinct room (e.g. 2x2 = 4 blocks).
const MIN_ROOM_FLOOR_CELLS: usize = 4;
/// Minimum total air volume for a distinct room.
const MIN_ROOM_VOLUME: usize = 8;

#[derive(Clone, Copy, PartialEq, Eq)]
enum CellClass {
    /// Player can walk through freely (air, carpet, pressure plate, torch, banner, sign, etc.).
    PassableAir,
    /// Openable passage separating rooms topologically (door, fence gate) — walkable by player!
    Portal,
    /// Climbable vertical block (ladder, scaffolding, vine) — walkable horizontally and vertically!
    Climbable,
    /// Step-able solid block (full cube, slab, stair, bed, chest, anvil, etc.).
    WalkableSolid,
    /// Non-full barrier that blocks player movement horizontally (fence, wall, pane, iron bars).
    TallBarrier,
    /// Liquid (water, lava) — not a dry walkable room floor.
    Fluid,
}

#[derive(Debug, Clone)]
pub struct DiscoveredRoom {
    pub room_id: usize,
    pub bounds: [i32; 6], // [x0, y0, z0, x1, y1, z1] inclusive world coords of interior air
    pub floor_y: i32,
    pub floor_area: usize,
    pub volume: usize,
    pub min_headroom: i32,
    pub avg_headroom: f32,
    pub reachable_by_player: bool,
    pub camera_eye: [f32; 3],
    pub overview_cam: [f32; 3],
    pub overview_look: [f32; 3],
    pub light_sources: usize,
    pub furniture_blocks: usize,
    pub decor_density_pct: f32,
    pub open_sky_pct: f32,
    pub floor_mat: String,
    pub wall_mat: String,
    pub ceiling_mat: String,
    pub distinct_surface_mats: usize,
    pub flags: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct InteriorAuditReport {
    pub query_bounds: [i32; 6],
    pub rooms: Vec<DiscoveredRoom>,
    pub total_rooms_found: usize,
    pub rooms_truncated: bool,
    pub total_unreachable_rooms: usize,
    pub total_dark_rooms: usize,
    pub total_bare_rooms: usize,
    pub total_leaky_roof_rooms: usize,
    pub total_monochrome_rooms: usize,
    pub all_unreachable_rooms: Vec<Value>,
    pub excluded_exterior_overhangs: usize,
    pub junction_cavities: Vec<Value>,
    pub doorway_clearance_issues: Vec<Value>,
    pub hollow_shafts: Vec<Value>,
    pub walk_seeds_used: usize,
    pub walkable_cells_reached: usize,
    pub total_doors_checked: usize,
}

impl InteriorAuditReport {
    pub fn to_json(&self) -> Value {
        let unreachable_count = self.total_unreachable_rooms;
        let dark_count = self.total_dark_rooms;
        let bare_count = self.total_bare_rooms;
        let leaky_count = self.total_leaky_roof_rooms;
        let mono_count = self.total_monochrome_rooms;

        let issue_count = unreachable_count
            + self.doorway_clearance_issues.len()
            + self.hollow_shafts.len()
            + dark_count
            + bare_count
            + leaky_count;

        let rooms_json: Vec<Value> = self
            .rooms
            .iter()
            .map(|r| {
                json!({
                    "room_id": r.room_id,
                    "bounds": r.bounds,
                    "size_whd": [
                        r.bounds[3] - r.bounds[0] + 1,
                        r.bounds[4] - r.bounds[1] + 1,
                        r.bounds[5] - r.bounds[2] + 1
                    ],
                    "floor_y": r.floor_y,
                    "floor_area": r.floor_area,
                    "volume": r.volume,
                    "min_headroom": r.min_headroom,
                    "avg_headroom": (r.avg_headroom * 10.0).round() / 10.0,
                    "reachable_by_player": r.reachable_by_player,
                    "camera_eye": [
                        (r.camera_eye[0] * 10.0).round() / 10.0,
                        (r.camera_eye[1] * 10.0).round() / 10.0,
                        (r.camera_eye[2] * 10.0).round() / 10.0
                    ],
                    "overview_cam": [
                        (r.overview_cam[0] * 10.0).round() / 10.0,
                        (r.overview_cam[1] * 10.0).round() / 10.0,
                        (r.overview_cam[2] * 10.0).round() / 10.0
                    ],
                    "overview_look": [
                        (r.overview_look[0] * 10.0).round() / 10.0,
                        (r.overview_look[1] * 10.0).round() / 10.0,
                        (r.overview_look[2] * 10.0).round() / 10.0
                    ],
                    "light_sources": r.light_sources,
                    "furniture_blocks": r.furniture_blocks,
                    "decor_density_pct": (r.decor_density_pct * 10.0).round() / 10.0,
                    "open_sky_pct": (r.open_sky_pct * 10.0).round() / 10.0,
                    "materials": {
                        "floor": r.floor_mat,
                        "wall": r.wall_mat,
                        "ceiling": r.ceiling_mat,
                        "distinct_surface_mats": r.distinct_surface_mats
                    },
                    "flags": r.flags
                })
            })
            .collect();

        let truncated_room_count = self.total_rooms_found.saturating_sub(self.rooms.len());
        let mut out = json!({
            "ok": true,
            "mode": "audit_interior",
            "query_bounds": self.query_bounds,
            "room_count": self.total_rooms_found,
            "total_rooms_found": self.total_rooms_found,
            "rooms_returned": self.rooms.len(),
            "rooms_truncated": self.rooms_truncated,
            "truncated_room_count": truncated_room_count,
            "excluded_exterior_overhangs": self.excluded_exterior_overhangs,
            "issue_count": issue_count,
            "summary": {
                "total_rooms": self.total_rooms_found,
                "reachable_rooms": self.total_rooms_found.saturating_sub(unreachable_count),
                "unreachable_rooms": unreachable_count,
                "dark_rooms": dark_count,
                "bare_rooms": bare_count,
                "leaky_roof_rooms": leaky_count,
                "monochrome_rooms": mono_count,
                "doorway_clearance_issues": self.doorway_clearance_issues.len(),
                "hollow_shafts": self.hollow_shafts.len(),
                "junction_cavities": self.junction_cavities.len(),
                "total_doors_checked": self.total_doors_checked,
                "walk_seeds_used": self.walk_seeds_used,
                "walkable_cells_reached": self.walkable_cells_reached
            },
            "rooms": rooms_json,
            "unreachable_rooms": self.all_unreachable_rooms,
            "doorway_clearance_issues": self.doorway_clearance_issues,
            "hollow_shafts": self.hollow_shafts
        });
        if !self.junction_cavities.is_empty() {
            out["junction_cavities"] = Value::Array(self.junction_cavities.clone());
        }
        out
    }
}

fn prop_val<'a>(spec: &'a str, key: &str) -> Option<&'a str> {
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

fn facing_delta(facing: &str) -> (i32, i32) {
    match facing {
        "north" => (0, -1),
        "south" => (0, 1),
        "west" => (-1, 0),
        "east" => (1, 0),
        _ => (0, -1),
    }
}

fn classify_block(id: u16, vis: &BlockVisual) -> CellClass {
    if id == 0 {
        return CellClass::PassableAir;
    }
    let base = vis.base_name.as_str();
    if vis.is_water || base == "lava" {
        return CellClass::Fluid;
    }
    if base == "ladder"
        || base == "scaffolding"
        || base == "vine"
        || base == "weeping_vines"
        || base == "twisting_vines"
    {
        return CellClass::Climbable;
    }
    match vis.shape {
        BlockShape::Door { .. } | BlockShape::FenceGate { .. } => CellClass::Portal,
        BlockShape::WallPost | BlockShape::FencePost | BlockShape::PaneThin => {
            CellClass::TallBarrier
        }
        BlockShape::Carpet
        | BlockShape::PressurePlate
        | BlockShape::Torch
        | BlockShape::WallTorch { .. }
        | BlockShape::Sign { .. }
        | BlockShape::Banner { .. }
        | BlockShape::HangingSign { .. }
        | BlockShape::WallFlat { .. }
        | BlockShape::CrossPlant => CellClass::PassableAir,
        BlockShape::Trapdoor { open: true, .. } => CellClass::PassableAir,
        BlockShape::Lantern { hanging: true }
        | BlockShape::ChainRod { .. }
        | BlockShape::EndRod { .. } => CellClass::PassableAir,
        _ => {
            if base == "air"
                || base == "cave_air"
                || base == "void_air"
                || base == "light"
                || base == "string"
                || base == "tripwire"
                || base == "tripwire_hook"
                || base == "lever"
                || base.ends_with("_button")
                || base == "snow"
                || base == "redstone_wire"
                || base == "rail"
                || base == "powered_rail"
                || base == "detector_rail"
                || base == "activator_rail"
                || base == "cobweb"
            {
                CellClass::PassableAir
            } else {
                CellClass::WalkableSolid
            }
        }
    }
}

fn is_emissive_light(id: u16, vis: &BlockVisual) -> bool {
    if id == 0 {
        return false;
    }
    let base = vis.base_name.as_str();
    let spec = vis.full_spec.as_str();
    if base == "campfire" || base == "soul_campfire" {
        return prop_val(spec, "lit") != Some("false");
    }
    if base.ends_with("_candle")
        || base == "candle"
        || base == "redstone_lamp"
        || base.ends_with("_copper_bulb")
        || base == "copper_bulb"
    {
        return prop_val(spec, "lit") == Some("true");
    }
    vis.emissive
        || matches!(
            base,
            "lantern"
                | "soul_lantern"
                | "copper_lantern"
                | "torch"
                | "soul_torch"
                | "wall_torch"
                | "soul_wall_torch"
                | "glowstone"
                | "sea_lantern"
                | "shroomlight"
                | "jack_o_lantern"
                | "ochre_froglight"
                | "pearlescent_froglight"
                | "verdant_froglight"
                | "end_rod"
                | "beacon"
                | "magma_block"
                | "crying_obsidian"
                | "enchanting_table"
                | "brewing_stand"
        )
        || base.ends_with("_lantern")
}

fn is_interior_furniture_or_decor(id: u16, vis: &BlockVisual) -> bool {
    if id == 0 || vis.is_water {
        return false;
    }
    let base = vis.base_name.as_str();
    // Mod custom 3D blocks used inside rooms (furniture/props) count automatically!
    if vis.baked_model.is_some() && !vis.is_full_cube {
        return true;
    }
    if matches!(
        vis.shape,
        BlockShape::Bed
            | BlockShape::ChestLike
            | BlockShape::Lectern { .. }
            | BlockShape::Cauldron
            | BlockShape::Anvil { .. }
            | BlockShape::Grindstone { .. }
            | BlockShape::Bell
            | BlockShape::FlowerPot { .. }
            | BlockShape::Carpet
            | BlockShape::Campfire
            | BlockShape::Lantern { .. }
            | BlockShape::Banner { .. }
            | BlockShape::Sign { .. }
            | BlockShape::HangingSign { .. }
            | BlockShape::PressurePlate
            | BlockShape::Hopper
            | BlockShape::EndRod { .. }
    ) {
        return true;
    }
    matches!(
        base,
        "bookshelf"
            | "chiseled_bookshelf"
            | "crafting_table"
            | "furnace"
            | "smoker"
            | "blast_furnace"
            | "barrel"
            | "loom"
            | "cartography_table"
            | "fletching_table"
            | "smithing_table"
            | "stonecutter"
            | "enchanting_table"
            | "brewing_stand"
            | "jukebox"
            | "note_block"
            | "composter"
            | "decorated_pot"
            | "cake"
            | "beacon"
            | "conduit"
            | "lodestone"
            | "respawn_anchor"
            | "crafter"
            | "scaffolding"
            | "hay_block"
    ) || base.ends_with("_shelf")
        || base.ends_with("_candle")
        || base == "candle"
        || base.ends_with("_shulker_box")
        || base == "shulker_box"
        || base.starts_with("potted_")
}

/// Blocks that block light/sky/enclosure rays (walls, roofs, glass, doors, slabs, stairs).
fn is_enclosure_blocker(id: u16, vis: &BlockVisual) -> bool {
    if id == 0 || vis.is_water {
        return false;
    }
    let cls = classify_block(id, vis);
    matches!(
        cls,
        CellClass::WalkableSolid | CellClass::TallBarrier | CellClass::Portal
    ) || matches!(vis.shape, BlockShape::Trapdoor { open: false, .. })
}

fn is_structural_surface_block(id: u16, vis: &BlockVisual) -> bool {
    if id == 0 || vis.is_water {
        return false;
    }
    vis.is_full_cube
        || matches!(
            vis.shape,
            BlockShape::SlabBottom | BlockShape::SlabTop | BlockShape::Stair { .. }
        )
}

/// Run full 3-stage deterministic interior room discovery, player walkability BFS, and livability QA.
pub fn analyze_interior(
    world: &World,
    bounds: [i32; 6],
    walk_start: Option<[i32; 3]>,
    max_rooms: usize,
) -> Result<InteriorAuditReport, String> {
    let [x0, y0, z0, x1, y1, z1] = [
        bounds[0].min(bounds[3]),
        bounds[1].min(bounds[4]),
        bounds[2].min(bounds[5]),
        bounds[0].max(bounds[3]),
        bounds[1].max(bounds[4]),
        bounds[2].max(bounds[5]),
    ];

    // Pad by +1 on X/Z/top so exterior flood-fill cleanly wraps the building perimeter.
    let gx0 = x0 - 1;
    let gy0 = y0 - 1;
    let gz0 = z0 - 1;
    let gx1 = x1 + 1;
    let gy1 = y1 + 1;
    let gz1 = z1 + 1;

    let nx = (gx1 - gx0 + 1) as usize;
    let ny = (gy1 - gy0 + 1) as usize;
    let nz = (gz1 - gz0 + 1) as usize;
    let total_cells = nx.saturating_mul(ny).saturating_mul(nz);
    if total_cells == 0 {
        return Err("audit_interior bounds are empty".to_string());
    }
    if total_cells > MAX_GRID_CELLS {
        return Err(format!(
            "audit_interior grid ({}x{}x{} = {} cells) exceeds {} cap; pass a tighter bounds box around the building",
            nx, ny, nz, total_cells, MAX_GRID_CELLS
        ));
    }

    let idx = |x: usize, y: usize, z: usize| -> usize { (y * nz + z) * nx + x };

    // Populate dense local caches (1 pass over world.get_id -> ultra-fast subsequent passes!).
    let mut ids = vec![0u16; total_cells];
    let mut classes = vec![CellClass::PassableAir; total_cells];
    let mut blockers = vec![false; total_cells];

    for ly in 0..ny {
        let wy = gy0 + ly as i32;
        for lz in 0..nz {
            let wz = gz0 + lz as i32;
            for lx in 0..nx {
                let wx = gx0 + lx as i32;
                let gid = world.get_id(wx, wy, wz);
                if gid != 0 {
                    let i = idx(lx, ly, lz);
                    ids[i] = gid;
                    let vis = world.palette.vis(gid);
                    classes[i] = classify_block(gid, vis);
                    blockers[i] = is_enclosure_blocker(gid, vis);
                }
            }
        }
    }

    // ------------------------------------------------------------------------
    // Stage 1A: Exterior 6-Neighbor BFS (Air + Climbable only; stops at walls, glass, portals)
    // ------------------------------------------------------------------------
    let mut is_exterior = vec![false; total_cells];
    let mut q: VecDeque<(usize, usize, usize)> = VecDeque::new();
    let enqueue_ext = |x: usize,
                       y: usize,
                       z: usize,
                       is_exterior: &mut [bool],
                       q: &mut VecDeque<(usize, usize, usize)>| {
        let i = idx(x, y, z);
        if !is_exterior[i]
            && matches!(
                classes[i],
                CellClass::PassableAir | CellClass::Climbable | CellClass::Fluid
            )
        {
            is_exterior[i] = true;
            q.push_back((x, y, z));
        }
    };

    for y in 0..ny {
        for z in 0..nz {
            enqueue_ext(0, y, z, &mut is_exterior, &mut q);
            enqueue_ext(nx - 1, y, z, &mut is_exterior, &mut q);
        }
        for x in 0..nx {
            enqueue_ext(x, y, 0, &mut is_exterior, &mut q);
            enqueue_ext(x, y, nz - 1, &mut is_exterior, &mut q);
        }
    }
    for z in 0..nz {
        for x in 0..nx {
            enqueue_ext(x, ny - 1, z, &mut is_exterior, &mut q);
        }
    }

    while let Some((x, y, z)) = q.pop_front() {
        let nbrs = [
            (x.wrapping_sub(1), y, z),
            (x + 1, y, z),
            (x, y.wrapping_sub(1), z),
            (x, y + 1, z),
            (x, y, z.wrapping_sub(1)),
            (x, y, z + 1),
        ];
        for (ax, ay, az) in nbrs {
            if ax < nx && ay < ny && az < nz {
                let ni = idx(ax, ay, az);
                if !is_exterior[ni] && !blockers[ni] {
                    is_exterior[ni] = true;
                    q.push_back((ax, ay, az));
                }
            }
        }
    }

    // ------------------------------------------------------------------------
    // Stage 1B: 6-Axis Ray Enclosure Prefix/Suffix Masks (detects covered rooms even with open archways!)
    // ------------------------------------------------------------------------
    let mut has_above = vec![false; total_cells];
    let mut has_below = vec![false; total_cells];
    let mut has_neg_x = vec![false; total_cells];
    let mut has_pos_x = vec![false; total_cells];
    let mut has_neg_z = vec![false; total_cells];
    let mut has_pos_z = vec![false; total_cells];

    // +Y / -Y sweeps
    for z in 0..nz {
        for x in 0..nx {
            let mut seen = false;
            for y in (0..ny).rev() {
                let i = idx(x, y, z);
                has_above[i] = seen;
                if blockers[i] {
                    seen = true;
                }
            }
            seen = false;
            for y in 0..ny {
                let i = idx(x, y, z);
                has_below[i] = seen;
                if blockers[i] {
                    seen = true;
                }
            }
        }
    }
    // ±X sweeps
    for y in 0..ny {
        for z in 0..nz {
            let mut seen = false;
            for x in 0..nx {
                let i = idx(x, y, z);
                has_neg_x[i] = seen;
                if blockers[i] {
                    seen = true;
                }
            }
            seen = false;
            for x in (0..nx).rev() {
                let i = idx(x, y, z);
                has_pos_x[i] = seen;
                if blockers[i] {
                    seen = true;
                }
            }
        }
    }
    // ±Z sweeps
    for y in 0..ny {
        for x in 0..nx {
            let mut seen = false;
            for z in 0..nz {
                let i = idx(x, y, z);
                has_neg_z[i] = seen;
                if blockers[i] {
                    seen = true;
                }
            }
            seen = false;
            for z in (0..nz).rev() {
                let i = idx(x, y, z);
                has_pos_z[i] = seen;
                if blockers[i] {
                    seen = true;
                }
            }
        }
    }

    // Interior candidate air: strictly inside the user query box, passable (non-portal),
    // AND either sealed from exterior OR roofed+floored+sheltered on >=3 cardinal sides.
    let mut interior_air = vec![false; total_cells];
    for y in 1..ny.saturating_sub(1) {
        for z in 1..nz.saturating_sub(1) {
            for x in 1..nx.saturating_sub(1) {
                let i = idx(x, y, z);
                if !matches!(classes[i], CellClass::PassableAir | CellClass::Climbable) {
                    continue;
                }
                let h_sides = (has_neg_x[i] as u8)
                    + (has_pos_x[i] as u8)
                    + (has_neg_z[i] as u8)
                    + (has_pos_z[i] as u8);
                let strictly_sealed = !is_exterior[i] && has_below[i];
                let sheltered_under_roof = has_above[i] && has_below[i] && h_sides >= 3;
                if strictly_sealed || sheltered_under_roof {
                    interior_air[i] = true;
                }
            }
        }
    }

    // ------------------------------------------------------------------------
    // Stage 1C: Standing Floor Cells + Archway-Throat Separation -> Distinct Rooms
    // ------------------------------------------------------------------------
    let is_floor_support = |x: usize, y: usize, z: usize| -> bool {
        if y == 0 {
            return false;
        }
        let below = classes[idx(x, y - 1, z)];
        matches!(below, CellClass::WalkableSolid | CellClass::Climbable)
    };

    // Standing cell: interior_air at y & y+1, walkable solid at y-1.
    let mut stand_cell = vec![false; total_cells];
    for y in 1..ny.saturating_sub(2) {
        for z in 1..nz.saturating_sub(1) {
            for x in 1..nx.saturating_sub(1) {
                let i = idx(x, y, z);
                let i_up = idx(x, y + 1, z);
                if interior_air[i]
                    && matches!(classes[i_up], CellClass::PassableAir | CellClass::Climbable)
                    && is_floor_support(x, y, z)
                {
                    stand_cell[i] = true;
                }
            }
        }
    }

    // Mark narrow 1-block doorway/archway throats (flanked by solid walls on both opposite sides
    // with a lintel above, AND opening out wider on at least one perpendicular side so genuine
    // long narrow corridors are NOT falsely erased!) as soft room dividers.
    let mut is_arch_throat = vec![false; total_cells];
    for y in 1..ny.saturating_sub(3) {
        for z in 1..nz.saturating_sub(1) {
            for x in 1..nx.saturating_sub(1) {
                let i = idx(x, y, z);
                if !stand_cell[i] {
                    continue;
                }
                let wall_x = |xx: usize, zz: usize| -> bool {
                    blockers[idx(xx - 1, y, zz)]
                        && blockers[idx(xx + 1, y, zz)]
                        && blockers[idx(xx - 1, y + 1, zz)]
                        && blockers[idx(xx + 1, y + 1, zz)]
                };
                let wall_z = |xx: usize, zz: usize| -> bool {
                    blockers[idx(xx, y, zz - 1)]
                        && blockers[idx(xx, y, zz + 1)]
                        && blockers[idx(xx, y + 1, zz - 1)]
                        && blockers[idx(xx, y + 1, zz + 1)]
                };
                let has_lintel =
                    blockers[idx(x, y + 2, z)] || (y + 3 < ny && blockers[idx(x, y + 3, z)]);
                let open_z = stand_cell[idx(x, y, z - 1)] && stand_cell[idx(x, y, z + 1)];
                let open_x = stand_cell[idx(x - 1, y, z)] && stand_cell[idx(x + 1, y, z)];
                let widens_z = (z >= 2 && !wall_x(x, z - 1)) || (z + 2 < nz && !wall_x(x, z + 1));
                let widens_x = (x >= 2 && !wall_z(x - 1, z)) || (x + 2 < nx && !wall_z(x + 1, z));
                if has_lintel
                    && ((wall_x(x, z) && open_z && widens_z && !wall_z(x, z))
                        || (wall_z(x, z) && open_x && widens_x && !wall_x(x, z)))
                {
                    is_arch_throat[i] = true;
                }
            }
        }
    }

    // Group standing floor cells on the same horizontal floor level (ignoring archway throats & portals)
    type RawRoomCells = (usize, Vec<(usize, usize, usize)>);
    let mut floor_label = vec![0usize; total_cells];
    let mut raw_rooms: Vec<RawRoomCells> = Vec::new();
    let mut next_rid = 1usize;

    for y in 1..ny.saturating_sub(2) {
        for z in 1..nz.saturating_sub(1) {
            for x in 1..nx.saturating_sub(1) {
                let i = idx(x, y, z);
                if !stand_cell[i] || is_arch_throat[i] || floor_label[i] != 0 {
                    continue;
                }
                let rid = next_rid;
                next_rid += 1;
                floor_label[i] = rid;
                let mut cells = Vec::new();
                let mut fq = VecDeque::new();
                fq.push_back((x, y, z));
                while let Some((cx, cy, cz)) = fq.pop_front() {
                    cells.push((cx, cy, cz));
                    // 4-connected on same floor level (keeps multi-story rooms distinct!)
                    for (dx, dz) in [(-1isize, 0isize), (1, 0), (0, -1), (0, 1)] {
                        let nx_ = (cx as isize + dx) as usize;
                        let nz_ = (cz as isize + dz) as usize;
                        if nx_ > 0 && nx_ < nx - 1 && nz_ > 0 && nz_ < nz - 1 {
                            let ni = idx(nx_, cy, nz_);
                            if stand_cell[ni] && !is_arch_throat[ni] && floor_label[ni] == 0 {
                                floor_label[ni] = rid;
                                fq.push_back((nx_, cy, nz_));
                            }
                        }
                    }
                }
                if cells.len() >= MIN_ROOM_FLOOR_CELLS {
                    raw_rooms.push((rid, cells));
                }
            }
        }
    }

    // ------------------------------------------------------------------------
    // Stage 2: Real Minecraft Player Walkability BFS (0.6 x 1.8 hitbox, <=1-block step)
    // ------------------------------------------------------------------------
    let mut can_stand = vec![false; total_cells];
    for y in 1..ny.saturating_sub(2) {
        for z in 0..nz {
            for x in 0..nx {
                let i = idx(x, y, z);
                let i_up = idx(x, y + 1, z);
                let pass_body = matches!(
                    classes[i],
                    CellClass::PassableAir | CellClass::Portal | CellClass::Climbable
                );
                let pass_head = matches!(
                    classes[i_up],
                    CellClass::PassableAir | CellClass::Portal | CellClass::Climbable
                );
                if pass_body && pass_head && is_floor_support(x, y, z) {
                    can_stand[i] = true;
                }
            }
        }
    }

    let mut visited_walk = vec![false; total_cells];
    let mut wq: VecDeque<(usize, usize, usize)> = VecDeque::new();
    let mut walk_seeds_used = 0usize;

    if let Some([sx, sy, sz]) = walk_start
        && sx >= gx0
        && sx <= gx1
        && sy >= gy0
        && sy <= gy1
        && sz >= gz0
        && sz <= gz1
    {
        let lx = (sx - gx0) as usize;
        let ly = (sy - gy0) as usize;
        let lz = (sz - gz0) as usize;
        // Allow +/-2 vertical snap in case caller passed floor Y instead of feet Y
        for dy in [0isize, 1, -1, 2] {
            let cy = ly as isize + dy;
            if cy >= 1 && cy < (ny as isize - 2) {
                let ci = idx(lx, cy as usize, lz);
                if can_stand[ci] && !visited_walk[ci] {
                    visited_walk[ci] = true;
                    wq.push_back((lx, cy as usize, lz));
                    walk_seeds_used += 1;
                    break;
                }
            }
        }
    }

    // Default seeds: all exterior walkable standing spots around the building perimeter!
    if walk_seeds_used == 0 {
        for y in 1..ny.saturating_sub(2) {
            for z in 0..nz {
                for x in 0..nx {
                    let on_border = x <= 1 || x >= nx - 2 || z <= 1 || z >= nz - 2;
                    let i = idx(x, y, z);
                    if can_stand[i]
                        && is_exterior[i]
                        && (on_border || !has_above[i])
                        && !visited_walk[i]
                    {
                        visited_walk[i] = true;
                        wq.push_back((x, y, z));
                        walk_seeds_used += 1;
                    }
                }
            }
        }
    }

    let mut walkable_cells_reached = 0usize;
    while let Some((x, y, z)) = wq.pop_front() {
        walkable_cells_reached += 1;
        let cur_i = idx(x, y, z);

        // Vertical climbing on ladders / scaffolding
        if classes[cur_i] == CellClass::Climbable {
            if y + 1 < ny.saturating_sub(2) {
                let up_i = idx(x, y + 1, z);
                let up_head = idx(x, y + 2, z);
                let pass_u = matches!(
                    classes[up_i],
                    CellClass::PassableAir | CellClass::Climbable | CellClass::Portal
                );
                let pass_uh = matches!(
                    classes[up_head],
                    CellClass::PassableAir | CellClass::Climbable | CellClass::Portal
                );
                if pass_u && pass_uh && !visited_walk[up_i] {
                    visited_walk[up_i] = true;
                    wq.push_back((x, y + 1, z));
                }
            }
            if y > 1 {
                let dn_i = idx(x, y - 1, z);
                if can_stand[dn_i] && !visited_walk[dn_i] {
                    visited_walk[dn_i] = true;
                    wq.push_back((x, y - 1, z));
                }
            }
        }

        // Cardinal horizontal moves with dy in {-1, 0, +1}
        for (dx, dz) in [(-1isize, 0isize), (1, 0), (0, -1), (0, 1)] {
            let nx_i = x as isize + dx;
            let nz_i = z as isize + dz;
            if nx_i < 0 || nx_i >= nx as isize || nz_i < 0 || nz_i >= nz as isize {
                continue;
            }
            let nx_ = nx_i as usize;
            let nz_ = nz_i as usize;

            for dy in [-1isize, 0, 1] {
                let ny_i = y as isize + dy;
                if ny_i < 1 || ny_i >= (ny as isize - 2) {
                    continue;
                }
                let ny_ = ny_i as usize;
                let ni = idx(nx_, ny_, nz_);
                if visited_walk[ni] {
                    continue;
                }
                let target_ok = can_stand[ni]
                    || (classes[ni] == CellClass::Climbable
                        && matches!(
                            classes[idx(nx_, ny_ + 1, nz_)],
                            CellClass::PassableAir | CellClass::Climbable
                        ));
                if !target_ok {
                    continue;
                }
                // Check headroom clearance during step-up (need air at current x, y+2)
                if dy == 1 {
                    if y + 2 >= ny {
                        continue;
                    }
                    let src_head = classes[idx(x, y + 2, z)];
                    if !matches!(
                        src_head,
                        CellClass::PassableAir | CellClass::Portal | CellClass::Climbable
                    ) {
                        continue;
                    }
                    // Cannot jump onto a tall barrier
                    if classes[idx(nx_, y, nz_)] == CellClass::TallBarrier {
                        continue;
                    }
                }
                // Check headroom clearance during step-down (need air at dest nx_, y+1)
                if dy == -1 {
                    let dst_head = classes[idx(nx_, y + 1, nz_)];
                    if !matches!(
                        dst_head,
                        CellClass::PassableAir | CellClass::Portal | CellClass::Climbable
                    ) {
                        continue;
                    }
                }
                visited_walk[ni] = true;
                wq.push_back((nx_, ny_, nz_));
            }
        }
    }

    // ------------------------------------------------------------------------
    // Stage 3A: Doorway Approach Clearance & Support Audit
    // ------------------------------------------------------------------------
    let mut doorway_clearance_issues: Vec<Value> = Vec::new();
    let mut total_doors_checked = 0usize;
    const MAX_ISSUES: usize = 30;

    for ly in 1..ny.saturating_sub(2) {
        let wy = gy0 + ly as i32;
        for lz in 1..nz.saturating_sub(1) {
            let wz = gz0 + lz as i32;
            for lx in 1..nx.saturating_sub(1) {
                let wx = gx0 + lx as i32;
                let gid = ids[idx(lx, ly, lz)];
                if gid == 0 {
                    continue;
                }
                let vis = world.palette.vis(gid);
                if !vis.base_name.ends_with("_door") {
                    continue;
                }
                if prop_val(&vis.full_spec, "half").unwrap_or("lower") != "lower" {
                    continue;
                }
                total_doors_checked += 1;
                let facing = prop_val(&vis.full_spec, "facing").unwrap_or("north");
                let (fdx, fdz) = facing_delta(facing);

                let mut side_problems: Vec<String> = Vec::new();
                for (side_name, sign) in [("front", 1i32), ("back", -1i32)] {
                    let ax = lx as i32 + sign * fdx;
                    let az = lz as i32 + sign * fdz;
                    if ax < 0 || ax >= nx as i32 || az < 0 || az >= nz as i32 {
                        continue;
                    }
                    let ux = ax as usize;
                    let uz = az as usize;
                    let c0 = classes[idx(ux, ly, uz)];
                    let c1 = classes[idx(ux, ly + 1, uz)];
                    let clear = matches!(
                        c0,
                        CellClass::PassableAir | CellClass::Portal | CellClass::Climbable
                    ) && matches!(
                        c1,
                        CellClass::PassableAir | CellClass::Portal | CellClass::Climbable
                    );
                    let support_1 = ly >= 1
                        && matches!(
                            classes[idx(ux, ly - 1, uz)],
                            CellClass::WalkableSolid | CellClass::Climbable
                        );
                    let support_2 = ly >= 2
                        && matches!(
                            classes[idx(ux, ly - 2, uz)],
                            CellClass::WalkableSolid | CellClass::Climbable
                        );
                    if !clear {
                        side_problems.push(format!(
                            "{} side ({},{},{}) blocked at body/head",
                            side_name,
                            wx + sign * fdx,
                            wy,
                            wz + sign * fdz
                        ));
                    } else if !support_1 && !support_2 {
                        side_problems.push(format!(
                            "{} side ({},{},{}) has drop-off (>2 blocks with no floor support)",
                            side_name,
                            wx + sign * fdx,
                            wy,
                            wz + sign * fdz
                        ));
                    }
                }
                if !side_problems.is_empty() && doorway_clearance_issues.len() < MAX_ISSUES {
                    doorway_clearance_issues.push(json!({
                        "pos": [wx, wy, wz],
                        "block": vis.full_spec,
                        "problems": side_problems
                    }));
                }
            }
        }
    }

    // ------------------------------------------------------------------------
    // Stage 3B: Hollow Vertical Shaft Detector (enclosed empty towers > 12 tall)
    // ------------------------------------------------------------------------
    let mut shaft_col = vec![false; nx * nz];
    let mut shaft_y_span = vec![(0usize, 0usize); nx * nz];
    const HOLLOW_SHAFT_MIN_HEIGHT: usize = 13;

    for lz in 1..nz.saturating_sub(1) {
        for lx in 1..nx.saturating_sub(1) {
            let mut run_start = 0usize;
            let mut run_len = 0usize;
            let mut best_start = 0usize;
            let mut best_len = 0usize;
            for ly in 1..ny.saturating_sub(1) {
                let i = idx(lx, ly, lz);
                let enclosed_empty = interior_air[i]
                    && classes[i] == CellClass::PassableAir
                    && has_neg_x[i]
                    && has_pos_x[i]
                    && has_neg_z[i]
                    && has_pos_z[i]
                    && has_above[i]
                    && has_below[i];
                if enclosed_empty {
                    if run_len == 0 {
                        run_start = ly;
                    }
                    run_len += 1;
                    if run_len > best_len {
                        best_len = run_len;
                        best_start = run_start;
                    }
                } else {
                    run_len = 0;
                }
            }
            if best_len >= HOLLOW_SHAFT_MIN_HEIGHT {
                let ci = lz * nx + lx;
                shaft_col[ci] = true;
                shaft_y_span[ci] = (best_start, best_start + best_len - 1);
            }
        }
    }

    let mut hollow_shafts: Vec<Value> = Vec::new();
    let mut shaft_vis = vec![false; nx * nz];
    for lz in 1..nz.saturating_sub(1) {
        for lx in 1..nx.saturating_sub(1) {
            let ci = lz * nx + lx;
            if !shaft_col[ci] || shaft_vis[ci] {
                continue;
            }
            let mut sq = VecDeque::new();
            shaft_vis[ci] = true;
            sq.push_back((lx, lz));
            let mut cells = Vec::new();
            let (mut sx0, mut sx1, mut sz0, mut sz1) = (lx, lx, lz, lz);
            let (mut sy0, mut sy1) = shaft_y_span[ci];
            while let Some((cx, cz)) = sq.pop_front() {
                cells.push((cx, cz));
                sx0 = sx0.min(cx);
                sx1 = sx1.max(cx);
                sz0 = sz0.min(cz);
                sz1 = sz1.max(cz);
                let (a, b) = shaft_y_span[cz * nx + cx];
                sy0 = sy0.min(a);
                sy1 = sy1.max(b);
                for (dx, dz) in [(-1isize, 0isize), (1, 0), (0, -1), (0, 1)] {
                    let nx_ = (cx as isize + dx) as usize;
                    let nz_ = (cz as isize + dz) as usize;
                    if nx_ > 0 && nx_ < nx - 1 && nz_ > 0 && nz_ < nz - 1 {
                        let nci = nz_ * nx + nx_;
                        if shaft_col[nci] && !shaft_vis[nci] {
                            shaft_vis[nci] = true;
                            sq.push_back((nx_, nz_));
                        }
                    }
                }
            }
            if cells.len() >= 4 && hollow_shafts.len() < MAX_ISSUES {
                hollow_shafts.push(json!({
                    "bounds": [
                        gx0 + sx0 as i32,
                        gy0 + sy0 as i32,
                        gz0 + sz0 as i32,
                        gx0 + sx1 as i32,
                        gy0 + sy1 as i32,
                        gz0 + sz1 as i32
                    ],
                    "footprint_area": cells.len(),
                    "clear_height": (sy1 - sy0 + 1),
                    "reason": "tall enclosed hollow shaft without intermediate floor slabs or stairs/ladders"
                }));
            }
        }
    }

    // ------------------------------------------------------------------------
    // Stage 3C: Per-Room Volumetric Expansion, Metrics & Optimal Camera Selection
    // ------------------------------------------------------------------------
    let mut rooms: Vec<DiscoveredRoom> = Vec::new();
    let mut excluded_exterior_overhangs = 0usize;
    let mut junction_cavities: Vec<Value> = Vec::new();

    for (_rid, floor_cells) in raw_rooms {
        let floor_ly = floor_cells[0].1;
        let floor_wy = gy0 + floor_ly as i32;
        let floor_area = floor_cells.len();

        let mut rx0 = usize::MAX;
        let mut rx1 = 0usize;
        let mut rz0 = usize::MAX;
        let mut rz1 = 0usize;
        let mut ry1 = floor_ly + 1;
        let mut volume = 0usize;
        let mut min_headroom = i32::MAX;
        let mut sum_headroom = 0usize;
        let mut open_sky_cols = 0usize;
        let mut reachable = false;
        let mut sealed_cells = 0usize;

        let mut floor_set: HashSet<(usize, usize)> = HashSet::with_capacity(floor_cells.len());
        let mut col_heights: HashMap<(usize, usize), usize> =
            HashMap::with_capacity(floor_cells.len());

        for &(lx, ly, lz) in &floor_cells {
            floor_set.insert((lx, lz));
            rx0 = rx0.min(lx);
            rx1 = rx1.max(lx);
            rz0 = rz0.min(lz);
            rz1 = rz1.max(lz);
            let ci_floor = idx(lx, ly, lz);
            if !is_exterior[ci_floor] {
                sealed_cells += 1;
            }
            if visited_walk[ci_floor] {
                reachable = true;
            }
            // Scan upward until ceiling blocker or top of grid
            let mut h = 0usize;
            let mut hit_ceil = false;
            for cy in ly..ny.saturating_sub(1) {
                let ci = idx(lx, cy, lz);
                if blockers[ci] {
                    hit_ceil = true;
                    break;
                }
                h += 1;
                if cy > ry1 {
                    ry1 = cy;
                }
            }
            if !hit_ceil {
                open_sky_cols += 1;
            }
            let h_clamped = h.max(2);
            volume += h_clamped;
            sum_headroom += h_clamped;
            min_headroom = min_headroom.min(h_clamped as i32);
            col_heights.insert((lx, lz), h_clamped);
        }

        if volume < MIN_ROOM_VOLUME {
            continue;
        }

        // Filter out exterior under-eave overhangs, shallow exterior facade/window-bay ledges, and
        // open pillared verandas/porches without ever falsely dropping furnished rooms or rooms with
        // interior stairwell cutouts!
        // Measure how many exterior-facing edges open straight out to outdoor sky (`!has_above`)
        // within 1..=3 blocks along their outward normal (interior tables/stairwells stay under the
        // building roof `has_above=true` so they NEVER inflate outdoor openness!).
        let sealed_cell_ratio = sealed_cells as f32 / floor_area.max(1) as f32;
        if sealed_cell_ratio < 0.25 {
            let mut perim_outer = 0usize;
            let mut perim_open_sky = 0usize;
            let ray_hits_open_sky =
                |sx: usize, sy: usize, sz: usize, dx: isize, dz: isize| -> bool {
                    for step in 1..=3isize {
                        let tx = sx as isize + dx * step;
                        let tz = sz as isize + dz * step;
                        if tx < 0 || tx >= nx as isize || tz < 0 || tz >= nz as isize {
                            return true;
                        }
                        let ti = idx(tx as usize, sy, tz as usize);
                        if blockers[ti] {
                            return false;
                        }
                        if is_exterior[ti] && !has_above[ti] {
                            return true;
                        }
                    }
                    false
                };
            for &(lx, ly, lz) in &floor_cells {
                let eye_y = (ly + 1).min(ny.saturating_sub(1));
                for (dx, dz) in [(-1isize, 0isize), (1, 0), (0, -1), (0, 1)] {
                    let nx_i = lx as isize + dx;
                    let nz_i = lz as isize + dz;
                    if nx_i < 0 || nz_i < 0 || nx_i >= nx as isize || nz_i >= nz as isize {
                        perim_outer += 1;
                        perim_open_sky += 1;
                        continue;
                    }
                    let nx_ = nx_i as usize;
                    let nz_ = nz_i as usize;
                    if !floor_set.contains(&(nx_, nz_)) {
                        let ni = idx(nx_, eye_y, nz_);
                        if blockers[ni] {
                            perim_outer += 1;
                        } else if ray_hits_open_sky(lx, eye_y, lz, dx, dz) {
                            perim_outer += 1;
                            perim_open_sky += 1;
                        }
                    }
                }
            }
            let open_sky_ratio = perim_open_sky as f32 / perim_outer.max(1) as f32;
            let span_x_c = rx1.saturating_sub(rx0) + 1;
            let span_z_c = rz1.saturating_sub(rz0) + 1;
            let is_shallow_open_sky_ledge = perim_open_sky >= 3 && span_x_c.min(span_z_c) <= 3;
            if (perim_open_sky >= 3 && open_sky_ratio >= 0.22) || is_shallow_open_sky_ledge {
                excluded_exterior_overhangs += 1;
                continue;
            }
        }

        // Compute 2D wall clearance distance inside this room's floor footprint via multi-source BFS
        // so the camera viewpoint NEVER lands inside an interior pillar or tight alcove!
        let mut wall_dist: HashMap<(usize, usize), u32> = HashMap::with_capacity(floor_cells.len());
        let mut dq: VecDeque<(usize, usize)> = VecDeque::new();
        for &(lx, _, lz) in &floor_cells {
            let touches_edge =
                [(-1isize, 0isize), (1, 0), (0, -1), (0, 1)]
                    .iter()
                    .any(|&(dx, dz)| {
                        let nx_ = (lx as isize + dx) as usize;
                        let nz_ = (lz as isize + dz) as usize;
                        !floor_set.contains(&(nx_, nz_))
                    });
            if touches_edge {
                wall_dist.insert((lx, lz), 1);
                dq.push_back((lx, lz));
            }
        }
        while let Some((cx, cz)) = dq.pop_front() {
            let d = wall_dist[&(cx, cz)];
            for (dx, dz) in [(-1isize, 0isize), (1, 0), (0, -1), (0, 1)] {
                let nx_ = (cx as isize + dx) as usize;
                let nz_ = (cz as isize + dz) as usize;
                if floor_set.contains(&(nx_, nz_)) && !wall_dist.contains_key(&(nx_, nz_)) {
                    wall_dist.insert((nx_, nz_), d + 1);
                    dq.push_back((nx_, nz_));
                }
            }
        }

        // Pick optimal unobstructed eye point (maximize wall clearance + headroom, break ties near centroid)
        let mean_x = floor_cells.iter().map(|c| c.0 as f32).sum::<f32>() / floor_area as f32;
        let mean_z = floor_cells.iter().map(|c| c.2 as f32).sum::<f32>() / floor_area as f32;
        let mut best_eye_cell = floor_cells[0];
        let mut best_eye_score = f32::NEG_INFINITY;
        for &(lx, ly, lz) in &floor_cells {
            let wd = *wall_dist.get(&(lx, lz)).unwrap_or(&1) as f32;
            let ch = *col_heights.get(&(lx, lz)).unwrap_or(&2) as f32;
            let dist_center = ((lx as f32 - mean_x).hypot(lz as f32 - mean_z)) * 0.08;
            let score = wd * 4.0 + ch.min(5.0) * 0.6 - dist_center;
            if score > best_eye_score {
                best_eye_score = score;
                best_eye_cell = (lx, ly, lz);
            }
        }
        let eye_h = (*col_heights
            .get(&(best_eye_cell.0, best_eye_cell.2))
            .unwrap_or(&3) as f32
            * 0.52)
            .clamp(1.35, 1.85);
        let camera_eye = [
            (gx0 + best_eye_cell.0 as i32) as f32 + 0.5,
            floor_wy as f32 + eye_h,
            (gz0 + best_eye_cell.2 as i32) as f32 + 0.5,
        ];

        // Pick best wide-angle diagonal overview camera inside the room:
        // evaluate candidate floor cells near the room's corners and maximize unobstructed ray distance
        // looking toward `camera_eye` (so the camera sits back in an open corner looking across the whole room!).
        let mut overview_cam = camera_eye;
        let mut overview_look = [
            camera_eye[0],
            (floor_wy as f32 + 1.35).min(camera_eye[1]),
            camera_eye[2] + 2.0,
        ];
        let mut best_diag_score = f32::NEG_INFINITY;
        for &(lx, _, lz) in &floor_cells {
            let ch = *col_heights.get(&(lx, lz)).unwrap_or(&2);
            if ch < 2 {
                continue;
            }
            let cx = (gx0 + lx as i32) as f32 + 0.5;
            let cy = floor_wy as f32 + (ch as f32 * 0.68).clamp(1.5, 3.2);
            let cz = (gz0 + lz as i32) as f32 + 0.5;
            let dx = camera_eye[0] - cx;
            let dy = (floor_wy as f32 + 1.15) - cy;
            let dz = camera_eye[2] - cz;
            let dist = (dx * dx + dy * dy + dz * dz).sqrt();
            if dist < 1.2 {
                continue;
            }
            // Verify clear line of sight along steps from (cx, cy, cz) to camera_eye
            let steps = (dist * 3.0).ceil() as usize;
            let mut blocked = false;
            for s in 1..steps {
                let t = s as f32 / steps as f32;
                let px = (cx + dx * t).floor() as i32 - gx0;
                let py = (cy + dy * t).floor() as i32 - gy0;
                let pz = (cz + dz * t).floor() as i32 - gz0;
                if px < 0
                    || px >= nx as i32
                    || py < 0
                    || py >= ny as i32
                    || pz < 0
                    || pz >= nz as i32
                {
                    blocked = true;
                    break;
                }
                if blockers[idx(px as usize, py as usize, pz as usize)] {
                    blocked = true;
                    break;
                }
            }
            if blocked {
                continue;
            }
            // Count open horizontal air neighbors right at camera eye height so wide-angle lenses
            // prefer an unobstructed corner rather than grazing a tall bookshelf/pillar 1 block away!
            let cam_ly = (cy.floor() as i32 - gy0).clamp(0, ny as i32 - 1) as usize;
            let mut open_near = 0u32;
            for (ndx, ndz) in [(-1isize, 0isize), (1, 0), (0, -1), (0, 1)] {
                let anx = (lx as isize + ndx) as usize;
                let anz = (lz as isize + ndz) as usize;
                if anx < nx && anz < nz && !blockers[idx(anx, cam_ly, anz)] {
                    open_near += 1;
                }
            }
            // Also check two offset flank rays (+/-0.55 block perpendicular) at 1.4 blocks out
            let hlen = dx.hypot(dz).max(1e-4);
            let px_n = -dz / hlen;
            let pz_n = dx / hlen;
            let mut flank_clear = 0u32;
            for side in [-0.65f32, 0.65f32] {
                let fx = (cx + (dx / hlen) * 1.3 + px_n * side).floor() as i32 - gx0;
                let fz = (cz + (dz / hlen) * 1.3 + pz_n * side).floor() as i32 - gz0;
                if fx >= 0
                    && fx < nx as i32
                    && fz >= 0
                    && fz < nz as i32
                    && !blockers[idx(fx as usize, cam_ly, fz as usize)]
                {
                    flank_clear += 1;
                }
            }
            let wd = *wall_dist.get(&(lx, lz)).unwrap_or(&1) as f32;
            let score = dist
                + (open_near as f32) * 0.9
                + (flank_clear as f32) * 1.6
                + wd.min(2.0) * 0.5
                + (ch.min(5) as f32) * 0.15;
            if score > best_diag_score {
                best_diag_score = score;
                overview_cam = [cx, cy, cz];
                overview_look = [camera_eye[0], floor_wy as f32 + 1.15, camera_eye[2]];
            }
        }
        // Fallback for tiny rooms (e.g. 2x2): look horizontally along longest axis
        if best_diag_score == f32::NEG_INFINITY {
            let span_x = (rx1 - rx0 + 1) as f32;
            let span_z = (rz1 - rz0 + 1) as f32;
            overview_look = if span_x >= span_z {
                [camera_eye[0] + 2.0, camera_eye[1] - 0.15, camera_eye[2]]
            } else {
                [camera_eye[0], camera_eye[1] - 0.15, camera_eye[2] + 2.0]
            };
        }

        // Scan room volume + 1-block shell for lighting, furniture/decor, and floor/wall/ceiling materials
        let mut light_positions: HashSet<(usize, usize, usize)> = HashSet::new();
        let mut furn_positions: HashSet<(usize, usize, usize)> = HashSet::new();
        let mut floor_mats: HashMap<String, usize> = HashMap::new();
        let mut wall_mats: HashMap<String, usize> = HashMap::new();
        let mut ceil_mats: HashMap<String, usize> = HashMap::new();

        for &(lx, ly, lz) in &floor_cells {
            let ch = *col_heights.get(&(lx, lz)).unwrap_or(&2);
            // Floor material at ly - 1
            if ly >= 1 {
                let fid = ids[idx(lx, ly - 1, lz)];
                if fid != 0 {
                    let fvis = world.palette.vis(fid);
                    if is_structural_surface_block(fid, fvis) {
                        *floor_mats.entry(fvis.base_name.clone()).or_insert(0) += 1;
                    }
                    if is_emissive_light(fid, fvis) {
                        light_positions.insert((lx, ly - 1, lz));
                    }
                }
            }
            // Ceiling material at ly + ch
            if ly + ch < ny {
                let cid = ids[idx(lx, ly + ch, lz)];
                if cid != 0 {
                    let cvis = world.palette.vis(cid);
                    if is_structural_surface_block(cid, cvis) {
                        *ceil_mats.entry(cvis.base_name.clone()).or_insert(0) += 1;
                    }
                    if is_emissive_light(cid, cvis) {
                        light_positions.insert((lx, ly + ch, lz));
                    }
                }
            }
            // Interior volume & immediate wall shell (1-block horizontal neighbors)
            for dy in 0..ch {
                let cy = ly + dy;
                if cy >= ny {
                    break;
                }
                let iid = ids[idx(lx, cy, lz)];
                if iid != 0 {
                    let ivis = world.palette.vis(iid);
                    if is_emissive_light(iid, ivis) {
                        light_positions.insert((lx, cy, lz));
                    }
                    if is_interior_furniture_or_decor(iid, ivis) {
                        furn_positions.insert((lx, cy, lz));
                    }
                }
                for (dx, dz) in [(-1isize, 0isize), (1, 0), (0, -1), (0, 1)] {
                    let nx_ = (lx as isize + dx) as usize;
                    let nz_ = (lz as isize + dz) as usize;
                    if nx_ < nx && nz_ < nz && !floor_set.contains(&(nx_, nz_)) {
                        let wid = ids[idx(nx_, cy, nz_)];
                        if wid != 0 {
                            let wvis = world.palette.vis(wid);
                            if is_emissive_light(wid, wvis) {
                                light_positions.insert((nx_, cy, nz_));
                            }
                            if is_interior_furniture_or_decor(wid, wvis) {
                                furn_positions.insert((nx_, cy, nz_));
                            } else if is_structural_surface_block(wid, wvis)
                                && !wvis.base_name.ends_with("_glass")
                            {
                                *wall_mats.entry(wvis.base_name.clone()).or_insert(0) += 1;
                            }
                        }
                    }
                }
            }
        }

        let top_mat = |m: &HashMap<String, usize>| -> String {
            m.iter()
                .max_by_key(|(_, c)| **c)
                .map(|(k, _)| k.clone())
                .unwrap_or_else(|| "none".to_string())
        };
        let floor_mat = top_mat(&floor_mats);
        let wall_mat = top_mat(&wall_mats);
        let ceiling_mat = top_mat(&ceil_mats);
        let mut surf_set: HashSet<&str> = HashSet::new();
        for s in [&floor_mat, &wall_mat, &ceiling_mat] {
            if s != "none" {
                surf_set.insert(s.as_str());
            }
        }
        let distinct_surface_mats = surf_set.len();

        let open_sky_pct = (open_sky_cols as f32 / floor_area as f32) * 100.0;
        let decor_density_pct = (furn_positions.len() as f32 / floor_area as f32) * 100.0;
        let avg_headroom = sum_headroom as f32 / floor_area as f32;

        // Narrow 1-block-wide dead interstitial wall cavities between adjacent volumes are reported
        // separately as `junction_cavities` rather than inflating habitable room counts.
        let room_span_x = rx1 - rx0 + 1;
        let room_span_z = rz1 - rz0 + 1;
        if !reachable
            && room_span_x.min(room_span_z) <= 1
            && floor_area < 9
            && light_positions.is_empty()
            && furn_positions.is_empty()
        {
            if junction_cavities.len() < MAX_ISSUES {
                junction_cavities.push(json!({
                    "bounds": [
                        gx0 + rx0 as i32,
                        floor_wy,
                        gz0 + rz0 as i32,
                        gx0 + rx1 as i32,
                        gy0 + ry1 as i32,
                        gz0 + rz1 as i32,
                    ],
                    "floor_area": floor_area,
                    "volume": volume,
                    "hint": "Narrow dead cavity trapped between adjacent walls; run ouranix_resolve_world(auto_seal_seams=true) to auto-fill."
                }));
            }
            continue;
        }

        let mut flags = Vec::new();
        if !reachable {
            flags.push("unreachable".to_string());
        }
        if light_positions.is_empty() && open_sky_pct < 5.0 {
            flags.push("dark".to_string());
        }
        if floor_area >= 9 && furn_positions.is_empty() {
            flags.push("bare_shell".to_string());
        }
        if open_sky_pct > 0.0 && open_sky_pct <= 15.0 {
            flags.push("leaky_roof".to_string());
        }
        if floor_area >= 9 && distinct_surface_mats == 1 && ceiling_mat != "none" {
            flags.push("monochrome".to_string());
        }
        if avg_headroom < 2.6 {
            flags.push("low_ceiling".to_string());
        }

        rooms.push(DiscoveredRoom {
            room_id: 0, // Assigned after sorting
            bounds: [
                gx0 + rx0 as i32,
                floor_wy,
                gz0 + rz0 as i32,
                gx0 + rx1 as i32,
                gy0 + ry1 as i32,
                gz0 + rz1 as i32,
            ],
            floor_y: floor_wy,
            floor_area,
            volume,
            min_headroom,
            avg_headroom,
            reachable_by_player: reachable,
            camera_eye,
            overview_cam,
            overview_look,
            light_sources: light_positions.len(),
            furniture_blocks: furn_positions.len(),
            decor_density_pct,
            open_sky_pct,
            floor_mat,
            wall_mat,
            ceiling_mat,
            distinct_surface_mats,
            flags,
        });
    }

    // Sort rooms: lowest floor first, then largest floor area first, then deterministic X/Z
    rooms.sort_by(|a, b| {
        a.floor_y
            .cmp(&b.floor_y)
            .then_with(|| b.floor_area.cmp(&a.floor_area))
            .then_with(|| a.bounds[0].cmp(&b.bounds[0]))
            .then_with(|| a.bounds[2].cmp(&b.bounds[2]))
    });
    for (i, r) in rooms.iter_mut().enumerate() {
        r.room_id = i + 1;
    }

    // Compute ALL summary totals & full unreachable room list BEFORE truncating the verbose `rooms` array
    // so summary counts are ALWAYS exact and never silently drop upper floors!
    let total_rooms_found = rooms.len();
    let total_unreachable_rooms = rooms.iter().filter(|r| !r.reachable_by_player).count();
    let total_dark_rooms = rooms
        .iter()
        .filter(|r| r.flags.iter().any(|f| f == "dark"))
        .count();
    let total_bare_rooms = rooms
        .iter()
        .filter(|r| r.flags.iter().any(|f| f == "bare_shell"))
        .count();
    let total_leaky_roof_rooms = rooms
        .iter()
        .filter(|r| r.flags.iter().any(|f| f == "leaky_roof"))
        .count();
    let total_monochrome_rooms = rooms
        .iter()
        .filter(|r| r.flags.iter().any(|f| f == "monochrome"))
        .count();
    let all_unreachable_rooms: Vec<Value> = rooms
        .iter()
        .filter(|r| !r.reachable_by_player)
        .take(128)
        .map(|r| {
            json!({
                "room_id": r.room_id,
                "bounds": r.bounds,
                "floor_y": r.floor_y,
                "floor_area": r.floor_area,
                "reason": "player (0.6x1.8, <=1-block step) cannot reach this room from exterior or walk_start"
            })
        })
        .collect();

    let cap = max_rooms.clamp(1, 256);
    let rooms_truncated = rooms.len() > cap;
    rooms.truncate(cap);

    Ok(InteriorAuditReport {
        query_bounds: [x0, y0, z0, x1, y1, z1],
        rooms,
        total_rooms_found,
        rooms_truncated,
        total_unreachable_rooms,
        total_dark_rooms,
        total_bare_rooms,
        total_leaky_roof_rooms,
        total_monochrome_rooms,
        all_unreachable_rooms,
        excluded_exterior_overhangs,
        junction_cavities,
        doorway_clearance_issues,
        hollow_shafts,
        walk_seeds_used,
        walkable_cells_reached,
        total_doors_checked,
    })
}

/// Render automatic GPU/CPU interior room photographs:
/// - `room_index = None`: 2x2 (up to 4 rooms) or 3x2 (5-6 rooms) contact sheet showing each
///   discovered room from its unobstructed corner-to-diagonal wide-angle camera!
/// - `room_index = Some(k)`: 2x2 360-degree N / E / S / W interior panorama from Room `#k`'s
///   guaranteed-unobstructed eye point!
pub struct InteriorRenderOpts<'a> {
    pub room_index: Option<usize>,
    pub max_rooms: usize,
    pub width: u32,
    pub height: u32,
    pub time_of_day: &'a str,
    pub walk_start: Option<[i32; 3]>,
}

pub fn render_interior_rooms_png(
    world: &World,
    bounds: [i32; 6],
    opts: &InteriorRenderOpts<'_>,
) -> Result<(Vec<u8>, Value), String> {
    let InteriorRenderOpts {
        room_index,
        max_rooms,
        width,
        height,
        time_of_day,
        walk_start,
    } = *opts;
    let report = analyze_interior(world, bounds, walk_start, max_rooms.clamp(1, 16))?;
    if report.rooms.is_empty() {
        return Err(
            "No enclosed interior rooms discovered in bounds (need >= 2x2 floor with >= 2-block headroom inside walls/roof)"
                .to_string(),
        );
    }

    // Use twilight by default when caller didn't force night/sunset so interior lanterns read warmly!
    let eff_tod = if time_of_day.is_empty() {
        "twilight"
    } else {
        time_of_day
    };

    if let Some(req_idx) = room_index {
        let room = report
            .rooms
            .iter()
            .find(|r| r.room_id == req_idx)
            .ok_or_else(|| {
                format!(
                    "room_index={} out of range (discovered {} rooms: 1..={})",
                    req_idx,
                    report.rooms.len(),
                    report.rooms.len()
                )
            })?;

        let pw = (width / 2).clamp(240, 960);
        let ph = (height / 2).clamp(160, 540);
        let full_w = pw * 2;
        let full_h = ph * 2;
        let mut canvas: ImageBuffer<Rgba<u8>, Vec<u8>> = ImageBuffer::new(full_w, full_h);

        let eye = room.camera_eye;
        let dirs: [([f32; 3], &str, u32, u32); 4] = [
            ([eye[0], eye[1] - 0.12, eye[2] - 4.0], "NORTH (-Z)", 0, 0),
            ([eye[0] + 4.0, eye[1] - 0.12, eye[2]], "EAST (+X)", pw, 0),
            ([eye[0], eye[1] - 0.12, eye[2] + 4.0], "SOUTH (+Z)", 0, ph),
            ([eye[0] - 4.0, eye[1] - 0.12, eye[2]], "WEST (-X)", pw, ph),
        ];

        for &(look, dir_lbl, ox, oy) in &dirs {
            let png = render_camera_png(
                world,
                &crate::raycast::CameraView::new(eye, look, 92.0, [pw, ph], 128.0, eff_tod, None),
            );
            if let Ok(im) = crate::io_guard::decode_image_standard(&png) {
                let mut rgba = im.to_rgba8();
                let badge = format!("R{} Y:{} {}", room.room_id, room.floor_y, dir_lbl);
                let fg = if room.reachable_by_player {
                    [125, 245, 255]
                } else {
                    [255, 140, 120]
                };
                crate::vision::draw_text_badge(
                    &mut rgba,
                    [8, 8],
                    &badge,
                    1,
                    fg,
                    [10, 16, 28],
                    0.84,
                );
                for y in 0..ph.min(rgba.height()) {
                    for x in 0..pw.min(rgba.width()) {
                        canvas.put_pixel(ox + x, oy + y, *rgba.get_pixel(x, y));
                    }
                }
            }
        }
        draw_grid_dividers(&mut canvas, 2, 2, pw, ph);

        let mut out = Cursor::new(Vec::new());
        canvas
            .write_to(&mut out, image::ImageFormat::Png)
            .map_err(|e| format!("PNG encode failed: {}", e))?;
        let mut meta = report.to_json();
        meta["preset"] = json!("interior_rooms");
        meta["sub_mode"] = json!("single_room_360");
        meta["focused_room_id"] = json!(room.room_id);
        meta["resolution"] = json!([full_w, full_h]);
        return Ok((out.into_inner(), meta));
    }

    // Multi-room contact sheet: 2x2 (<=4 rooms) or 3x2 (5..=6 rooms)
    let shown = report.rooms.len().min(max_rooms.clamp(1, 6));
    let (cols, rows_n) = if shown <= 1 {
        (1u32, 1u32)
    } else if shown <= 2 {
        (2u32, 1u32)
    } else if shown <= 4 {
        (2u32, 2u32)
    } else {
        (3u32, 2u32)
    };
    let pw = (width / cols).clamp(240, 960);
    let ph = (height / rows_n).clamp(160, 540);
    let full_w = pw * cols;
    let full_h = ph * rows_n;
    let mut canvas: ImageBuffer<Rgba<u8>, Vec<u8>> =
        ImageBuffer::from_pixel(full_w, full_h, Rgba([14, 18, 28, 255]));

    for (idx, room) in report.rooms.iter().take(shown).enumerate() {
        let col = (idx as u32) % cols;
        let row = (idx as u32) / cols;
        let ox = col * pw;
        let oy = row * ph;

        let png = render_camera_png(
            world,
            &crate::raycast::CameraView::new(
                room.overview_cam,
                room.overview_look,
                84.0,
                [pw, ph],
                128.0,
                eff_tod,
                None,
            ),
        );
        if let Ok(im) = crate::io_guard::decode_image_standard(&png) {
            let mut rgba = im.to_rgba8();
            let rw = room.bounds[3] - room.bounds[0] + 1;
            let rd = room.bounds[5] - room.bounds[2] + 1;
            let status = if room.flags.is_empty() {
                "OK".to_string()
            } else {
                room.flags
                    .iter()
                    .take(2)
                    .map(|f| match f.as_str() {
                        "unreachable" => "SEALED",
                        "dark" => "DARK",
                        "bare_shell" => "BARE",
                        "leaky_roof" => "LEAK",
                        "monochrome" => "MONO",
                        "low_ceiling" => "LOW",
                        other => other,
                    })
                    .collect::<Vec<_>>()
                    .join(" ")
            };
            let badge = format!(
                "R{} Y:{} {}X{} {}",
                room.room_id, room.floor_y, rw, rd, status
            );
            let fg = if room.flags.is_empty() {
                [125, 250, 175]
            } else if !room.reachable_by_player {
                [255, 115, 115]
            } else {
                [255, 215, 110]
            };
            crate::vision::draw_text_badge(&mut rgba, [8, 8], &badge, 1, fg, [10, 16, 28], 0.86);
            for y in 0..ph.min(rgba.height()) {
                for x in 0..pw.min(rgba.width()) {
                    canvas.put_pixel(ox + x, oy + y, *rgba.get_pixel(x, y));
                }
            }
        }
    }
    draw_grid_dividers(&mut canvas, cols, rows_n, pw, ph);

    let mut out = Cursor::new(Vec::new());
    canvas
        .write_to(&mut out, image::ImageFormat::Png)
        .map_err(|e| format!("PNG encode failed: {}", e))?;
    let mut meta = report.to_json();
    meta["preset"] = json!("interior_rooms");
    meta["sub_mode"] = json!("multi_room_board");
    meta["rooms_photographed"] = json!(shown);
    meta["resolution"] = json!([full_w, full_h]);
    Ok((out.into_inner(), meta))
}

/// True-orthographic upward (`+Y`) inspection view that strips away ground/foundation layers
/// (`y < y0 + strip_bottom_layers`) so roof overhangs, soffits, brackets, jetties, ceilings,
/// and hanging lanterns can be inspected unobstructed on Hardware GPU or CPU!
pub fn render_underside_png(
    world: &World,
    bounds: [i32; 6],
    strip_bottom_layers: i32,
    width: u32,
    height: u32,
    time_of_day: &str,
    overlay_grid: bool,
) -> Result<(Vec<u8>, Value), String> {
    let [x0, y0, z0, x1, y1, z1] = [
        bounds[0].min(bounds[3]),
        bounds[1].min(bounds[4]),
        bounds[2].min(bounds[5]),
        bounds[0].max(bounds[3]),
        bounds[1].max(bounds[4]),
        bounds[2].max(bounds[5]),
    ];
    let w = width.clamp(240, 1920);
    let h = height.clamp(160, 1080);
    let aspect = w as f32 / h as f32;

    let sx = (x1 - x0 + 1).max(4) as f32;
    let sz = (z1 - z0 + 1).max(4) as f32;
    let cx = (x0 + x1) as f32 * 0.5 + 0.5;
    let cz = (z0 + z1) as f32 * 0.5 + 0.5;

    let strip = strip_bottom_layers.clamp(0, (y1 - y0).max(0));
    let start_y = if strip == 0 {
        y0 as f32 - 0.5
    } else {
        (y0 + strip) as f32 + 0.02
    };
    let cam = [cx, start_y, cz];
    let look = [cx, (y1 + 20) as f32, cz];
    let half_h = (sz * 0.58).max((sx * 0.58) / aspect.max(0.5)).max(3.0);
    let max_d = ((y1 - y0) as f32 + 64.0).clamp(64.0, 2048.0);

    let png = render_camera_png(
        world,
        &crate::raycast::CameraView::new(cam, look, -half_h, [w, h], max_d, time_of_day, None),
    );
    let mut rgba = crate::io_guard::decode_image_standard(&png)
        .map_err(|e| format!("Decode underside render failed: {}", e))?
        .to_rgba8();
    if overlay_grid {
        crate::vision::overlay_a1_c3_grid(&mut rgba, true);
    }
    let cut_y = y0 + strip;
    let badge = format!(
        "UNDERSIDE ORTHO Y>={} ({}X{})",
        cut_y,
        x1 - x0 + 1,
        z1 - z0 + 1
    );
    crate::vision::draw_text_badge(
        &mut rgba,
        [10, 10],
        &badge,
        1,
        [125, 245, 255],
        [10, 16, 28],
        0.86,
    );

    let mut out = Cursor::new(Vec::new());
    rgba.write_to(&mut out, image::ImageFormat::Png)
        .map_err(|e| format!("PNG encode failed: {}", e))?;
    let meta = json!({
        "preset": "underside",
        "projection": "ortho",
        "bounds": [x0, y0, z0, x1, y1, z1],
        "strip_bottom_layers": strip,
        "cut_min_y": cut_y,
        "resolution": [w, h],
        "note": "Looking straight up (+Y) from Y>=cut_min_y with ground layers stripped to inspect eaves, soffits, brackets, overhangs, and ceiling seams."
    });
    Ok((out.into_inner(), meta))
}

fn draw_grid_dividers(
    canvas: &mut ImageBuffer<Rgba<u8>, Vec<u8>>,
    cols: u32,
    rows: u32,
    pw: u32,
    ph: u32,
) {
    let border = Rgba([22u8, 30, 44, 255]);
    let full_w = canvas.width();
    let full_h = canvas.height();
    for c in 1..cols {
        let x = c * pw;
        for y in 0..full_h {
            if x > 0 {
                canvas.put_pixel(x - 1, y, border);
            }
            if x < full_w {
                canvas.put_pixel(x, y, border);
            }
        }
    }
    for r in 1..rows {
        let y = r * ph;
        for x in 0..full_w {
            if y > 0 {
                canvas.put_pixel(x, y - 1, border);
            }
            if y < full_h {
                canvas.put_pixel(x, y, border);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn test_world() -> World {
        World::new(Path::new("assets"))
    }

    fn set_blk(w: &mut World, x: i32, y: i32, z: i32, spec: &str) {
        let id = w.palette.get_or_insert(spec);
        w.set_id(x, y, z, id);
    }

    fn fill(w: &mut World, p0: [i32; 3], p1: [i32; 3], spec: &str) {
        let id = w.palette.get_or_insert(spec);
        for y in p0[1]..=p1[1] {
            for z in p0[2]..=p1[2] {
                for x in p0[0]..=p1[0] {
                    w.set_id(x, y, z, id);
                }
            }
        }
    }

    #[test]
    fn two_story_furnished_house_discovers_two_reachable_rooms_with_zero_issues() {
        let mut w = test_world();
        // Flat grass yard
        fill(&mut w, [-4, 63, -4], [14, 63, 14], "minecraft:grass_block");
        // Two-story house shell: X in [0..10], Z in [0..8], Floor 1 at y=64 (air y=65..67),
        // Floor 2 slab at y=68 (air y=69..71), Roof at y=72 with 1-block eaves overhang!
        fill(&mut w, [0, 64, 0], [10, 64, 8], "minecraft:spruce_planks");
        fill(
            &mut w,
            [0, 65, 0],
            [10, 71, 8],
            "minecraft:white_terracotta",
        );
        fill(&mut w, [1, 65, 1], [9, 67, 7], "minecraft:air");
        fill(&mut w, [0, 68, 0], [10, 68, 8], "minecraft:oak_planks");
        fill(&mut w, [1, 69, 1], [9, 71, 7], "minecraft:air");
        fill(
            &mut w,
            [-1, 72, -1],
            [11, 72, 9],
            "minecraft:dark_oak_planks",
        );
        // Timber corner pillars & warm windows
        for (px, pz) in [(0, 0), (10, 0), (0, 8), (10, 8)] {
            fill(
                &mut w,
                [px, 64, pz],
                [px, 72, pz],
                "minecraft:spruce_log[axis=y]",
            );
        }
        fill(
            &mut w,
            [2, 66, 0],
            [3, 66, 0],
            "minecraft:light_gray_stained_glass_pane",
        );
        fill(
            &mut w,
            [7, 66, 0],
            [8, 66, 0],
            "minecraft:light_gray_stained_glass_pane",
        );
        fill(
            &mut w,
            [3, 70, 0],
            [7, 70, 0],
            "minecraft:light_gray_stained_glass_pane",
        );

        // Ground entrance door at (5, 65..66, 0) facing south
        set_blk(
            &mut w,
            5,
            65,
            0,
            "minecraft:oak_door[facing=south,half=lower,hinge=left,open=false]",
        );
        set_blk(
            &mut w,
            5,
            66,
            0,
            "minecraft:oak_door[facing=south,half=upper,hinge=left,open=false]",
        );
        // Entry step outside
        set_blk(&mut w, 5, 64, -1, "minecraft:stone_brick_slab[type=bottom]");

        // Working staircase up along east interior wall (x=9, z=2..5) with open stairwell hole at y=68
        set_blk(
            &mut w,
            9,
            65,
            2,
            "minecraft:oak_stairs[facing=south,half=bottom]",
        );
        set_blk(
            &mut w,
            9,
            66,
            3,
            "minecraft:oak_stairs[facing=south,half=bottom]",
        );
        set_blk(
            &mut w,
            9,
            67,
            4,
            "minecraft:oak_stairs[facing=south,half=bottom]",
        );
        set_blk(
            &mut w,
            9,
            68,
            5,
            "minecraft:oak_stairs[facing=south,half=bottom]",
        );
        // Clear stairwell headroom in floor 2 deck
        fill(&mut w, [9, 68, 2], [9, 68, 4], "minecraft:air");

        // Furnish & light BOTH floors (rugs, bookshelves, workbench, hearth, bed, hanging lanterns)
        fill(&mut w, [4, 65, 3], [6, 65, 5], "minecraft:red_carpet");
        set_blk(&mut w, 5, 67, 4, "minecraft:lantern[hanging=true]");
        set_blk(&mut w, 1, 65, 2, "minecraft:bookshelf");
        set_blk(&mut w, 1, 66, 2, "minecraft:bookshelf");
        set_blk(&mut w, 1, 65, 3, "minecraft:loom[facing=east]");
        set_blk(&mut w, 1, 65, 4, "minecraft:crafting_table");
        set_blk(&mut w, 1, 65, 5, "minecraft:barrel[facing=east]");
        set_blk(&mut w, 5, 65, 7, "minecraft:campfire[lit=true]");
        set_blk(&mut w, 5, 66, 7, "minecraft:iron_bars");
        set_blk(&mut w, 5, 71, 4, "minecraft:lantern[hanging=true]");
        set_blk(&mut w, 2, 69, 2, "minecraft:red_bed[facing=east,part=foot]");
        set_blk(&mut w, 3, 69, 2, "minecraft:red_bed[facing=east,part=head]");
        set_blk(&mut w, 1, 69, 5, "minecraft:lectern[facing=east]");
        fill(&mut w, [4, 69, 3], [6, 69, 5], "minecraft:blue_carpet");

        let rep = analyze_interior(&w, [-1, 63, -2, 11, 73, 9], None, 8).expect("analyze_interior");
        assert_eq!(
            rep.rooms.len(),
            2,
            "expected 2 rooms (ground + upper), got {:?}",
            rep.rooms
        );
        assert!(
            rep.rooms.iter().all(|r| r.reachable_by_player),
            "both floors should be reachable: {:?}",
            rep.rooms
        );
        assert!(
            rep.doorway_clearance_issues.is_empty(),
            "doorway should be clear: {:?}",
            rep.doorway_clearance_issues
        );
        assert!(rep.hollow_shafts.is_empty());
        assert_eq!(
            rep.to_json()["issue_count"].as_u64().unwrap(),
            0,
            "expected 0 issues: {}",
            rep.to_json()
        );

        // Verify interior_rooms multi-room board, single-room 360°, and underside renders produce valid PNGs!
        let (png_board, meta_board) = render_interior_rooms_png(
            &w,
            [-1, 63, -2, 11, 73, 9],
            &InteriorRenderOpts {
                room_index: None,
                max_rooms: 4,
                width: 960,
                height: 480,
                time_of_day: "twilight",
                walk_start: None,
            },
        )
        .expect("render multi-room board");
        assert!(png_board.starts_with(b"\x89PNG"));
        assert_eq!(meta_board["rooms_photographed"].as_u64().unwrap(), 2);

        let (png_360, meta_360) = render_interior_rooms_png(
            &w,
            [-1, 63, -2, 11, 73, 9],
            &InteriorRenderOpts {
                room_index: Some(1),
                max_rooms: 4,
                width: 960,
                height: 540,
                time_of_day: "twilight",
                walk_start: None,
            },
        )
        .expect("render single room 360");
        assert!(png_360.starts_with(b"\x89PNG"));
        assert_eq!(meta_360["focused_room_id"].as_u64().unwrap(), 1);

        let (png_under, meta_under) =
            render_underside_png(&w, [-1, 64, -1, 11, 72, 9], 1, 640, 480, "day", false)
                .expect("render underside");
        assert!(png_under.starts_with(b"\x89PNG"));
        assert_eq!(meta_under["cut_min_y"].as_i64().unwrap(), 65);

        if let Ok(out_dir) = std::env::var("OURANIX_INTERIOR_VERIFY_DIR") {
            let dir = Path::new(&out_dir);
            let _ = std::fs::create_dir_all(dir);
            let _ = std::fs::write(dir.join("interior_board.png"), &png_board);
            let _ = std::fs::write(dir.join("interior_room1_360.png"), &png_360);
            let _ = std::fs::write(dir.join("underside_ortho.png"), &png_under);
        }
    }

    #[test]
    fn detects_sealed_dark_bare_rooms_hollow_shaft_and_blocked_door() {
        let mut w = test_world();
        fill(&mut w, [-2, 63, -2], [22, 63, 12], "minecraft:grass_block");

        // 1. Completely sealed, dark, bare, monochrome stone box: X [0..6], Z [0..6], Y [64..69]
        fill(&mut w, [0, 64, 0], [6, 69, 6], "minecraft:stone_bricks");
        fill(&mut w, [1, 65, 1], [5, 68, 5], "minecraft:air");

        // 2. Hollow 16-block tall empty tower shaft: X [10..15], Z [0..5], Y [64..82]
        fill(&mut w, [10, 64, 0], [15, 82, 5], "minecraft:cobblestone");
        fill(&mut w, [11, 65, 1], [14, 81, 4], "minecraft:air");

        // 3. Doorway blocked immediately behind by stone wall
        set_blk(
            &mut w,
            3,
            65,
            0,
            "minecraft:oak_door[facing=south,half=lower]",
        );
        set_blk(
            &mut w,
            3,
            66,
            0,
            "minecraft:oak_door[facing=south,half=upper]",
        );
        set_blk(&mut w, 3, 65, 1, "minecraft:stone");
        set_blk(&mut w, 3, 66, 1, "minecraft:stone");

        let rep = analyze_interior(&w, [-1, 63, -1, 16, 83, 7], None, 8).expect("analyze defects");
        assert!(!rep.rooms.is_empty());
        assert!(
            rep.rooms.iter().any(|r| !r.reachable_by_player),
            "should flag sealed unreachable room"
        );
        assert!(
            rep.rooms
                .iter()
                .any(|r| r.flags.contains(&"dark".to_string())),
            "should flag dark room"
        );
        assert!(
            rep.rooms
                .iter()
                .any(|r| r.flags.contains(&"bare_shell".to_string())),
            "should flag bare room"
        );
        assert!(
            rep.rooms
                .iter()
                .any(|r| r.flags.contains(&"monochrome".to_string())),
            "should flag monochrome box"
        );
        assert!(
            !rep.doorway_clearance_issues.is_empty(),
            "should catch blocked door back side"
        );
        assert!(
            !rep.hollow_shafts.is_empty(),
            "should catch 17-block hollow empty tower shaft"
        );
    }

    #[test]
    fn open_archway_separates_adjacent_rooms_and_avoids_central_pillar_for_camera() {
        let mut w = test_world();
        fill(&mut w, [-2, 63, -2], [16, 63, 10], "minecraft:grass_block");
        // Two rooms side-by-side separated by partition wall at x=7 with 1-wide open archway at z=4
        fill(&mut w, [0, 64, 0], [14, 64, 8], "minecraft:oak_planks");
        fill(&mut w, [0, 65, 0], [14, 68, 8], "minecraft:stone_bricks");
        fill(&mut w, [1, 65, 1], [6, 67, 7], "minecraft:air");
        fill(&mut w, [8, 65, 1], [13, 67, 7], "minecraft:air");
        // Open 1-wide archway at x=7, z=4, y=65..66 (lintel at y=67!)
        fill(&mut w, [7, 65, 4], [7, 66, 4], "minecraft:air");
        // Open front entrance at x=3, z=0, y=65..66
        fill(&mut w, [3, 65, 0], [3, 66, 0], "minecraft:air");
        // Put a central solid pillar right at room 1's geometric center (3, 65..67, 4)
        fill(
            &mut w,
            [3, 65, 4],
            [3, 67, 4],
            "minecraft:spruce_log[axis=y]",
        );

        let rep = analyze_interior(&w, [-1, 63, -1, 15, 69, 9], None, 8).expect("analyze arch");
        assert_eq!(
            rep.rooms.len(),
            2,
            "open archway should separate into 2 rooms: {:?}",
            rep.rooms
        );
        assert!(
            rep.rooms.iter().all(|r| r.reachable_by_player),
            "both rooms should be reachable via open archway"
        );
        // Verify camera_eye of room 1 is NOT inside the solid pillar at (3, _, 4)!
        for r in &rep.rooms {
            let ex = r.camera_eye[0].floor() as i32;
            let ey = r.camera_eye[1].floor() as i32;
            let ez = r.camera_eye[2].floor() as i32;
            assert_eq!(
                w.get_id(ex, ey, ez),
                0,
                "camera_eye {:?} landed in solid block!",
                r.camera_eye
            );
        }
    }

    #[test]
    fn audit_interior_untruncated_counts_and_excludes_eaves_and_open_veranda() {
        let mut w = test_world();
        fill(&mut w, [-6, 63, -6], [22, 63, 14], "minecraft:grass_block");
        // Main 3-room building: X in [0..18], Z in [0..8], walls y=64..68, roof y=69 with deep 3-block south veranda/eave!
        fill(&mut w, [0, 64, 0], [18, 69, 8], "minecraft:stone_bricks");
        let lan = w.palette.get_or_insert("minecraft:lantern[hanging=true]");
        // Room A (reachable, x=1..5, z=1..7)
        fill(&mut w, [1, 65, 1], [5, 68, 7], "minecraft:air");
        fill(&mut w, [3, 65, 8], [3, 66, 8], "minecraft:air"); // south doorway
        w.set_id(3, 68, 4, lan);
        // Room B (reachable, x=7..11, z=1..7, connected via archway from Room A)
        fill(&mut w, [7, 65, 1], [11, 68, 7], "minecraft:air");
        fill(&mut w, [6, 65, 4], [6, 66, 4], "minecraft:air");
        w.set_id(9, 68, 4, lan);
        // Room C (SEALED unreachable room, x=13..17, z=1..7)
        fill(&mut w, [13, 65, 1], [17, 68, 7], "minecraft:air");
        // Deep open pillared veranda on south side: roof extends to z=12, posts only at corners
        fill(
            &mut w,
            [-2, 69, -2],
            [20, 69, 12],
            "minecraft:spruce_planks",
        );
        fill(&mut w, [0, 64, 9], [18, 64, 12], "minecraft:spruce_planks");
        for px in [0, 6, 12, 18] {
            fill(
                &mut w,
                [px, 65, 12],
                [px, 68, 12],
                "minecraft:spruce_log[axis=y]",
            );
        }

        // Request max_rooms=1 to force truncation and verify summary counts are computed BEFORE truncation!
        let rep = analyze_interior(&w, [-4, 63, -4, 22, 71, 14], None, 1)
            .expect("analyze truncated with veranda");
        assert_eq!(rep.rooms.len(), 1, "rooms list should obey max_rooms=1");
        assert!(rep.rooms_truncated, "rooms_truncated must be true");
        assert!(
            rep.total_rooms_found >= 3,
            "total_rooms_found must count all 3 interior rooms before truncation, got {}",
            rep.total_rooms_found
        );
        assert!(
            rep.total_unreachable_rooms >= 1 && !rep.all_unreachable_rooms.is_empty(),
            "Unreachable Room C must still be counted in total_unreachable_rooms even when truncated: {:?}",
            rep
        );
        // None of the detected rooms should be the exterior open veranda (z >= 9)!
        for r in &rep.rooms {
            assert!(
                r.bounds[5] <= 8,
                "Open exterior veranda/eave must NOT be classified as an interior room: {:?}",
                r
            );
        }
    }
}
