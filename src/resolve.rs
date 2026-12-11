use crate::palette::{BlockShape, BlockVisual};
use crate::world::{World, sec_idx};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Debug, Clone, Serialize)]
pub struct ResolveReport {
    pub stairs_joined: usize,
    pub blocks_waterlogged: usize,
    pub leaves_persisted: usize,
    pub walls_connected: usize,
    pub mod_blocks_connected: usize,
    pub roof_leaks_sealed: usize,
    pub seam_leaks_sealed: usize,
    pub junction_cavities_filled: usize,
    pub dirty_chunks: usize,
}

fn parse_props(full_spec: &str) -> (String, Vec<(String, String)>) {
    match full_spec.find('[') {
        Some(i) => {
            let head = full_spec[..i].to_string();
            let inner = full_spec[i + 1..].trim_end_matches(']');
            let mut props = Vec::new();
            for kv in inner.split(',') {
                if let Some(eq) = kv.find('=') {
                    let k = kv[..eq].trim();
                    let v = kv[eq + 1..].trim();
                    if !k.is_empty() && !v.is_empty() {
                        props.push((k.to_string(), v.to_string()));
                    }
                }
            }
            (head, props)
        }
        None => (full_spec.to_string(), Vec::new()),
    }
}

fn build_spec(head: &str, mut props: Vec<(String, String)>) -> String {
    props.sort_by(|a, b| a.0.cmp(&b.0));
    props.dedup_by(|a, b| a.0 == b.0);
    if props.is_empty() {
        head.to_string()
    } else {
        let joined: Vec<String> = props
            .into_iter()
            .map(|(k, v)| format!("{}={}", k, v))
            .collect();
        format!("{}[{}]", head, joined.join(","))
    }
}

fn set_prop(props: &mut Vec<(String, String)>, key: &str, val: &str) {
    for (k, v) in props.iter_mut() {
        if k == key {
            *v = val.to_string();
            return;
        }
    }
    props.push((key.to_string(), val.to_string()));
}

fn get_prop<'a>(props: &'a [(String, String)], key: &str) -> Option<&'a str> {
    props
        .iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.as_str())
}

fn parse_facing_opt(props: &[(String, String)]) -> u8 {
    match get_prop(props, "facing") {
        Some("south") => 1,
        Some("west") => 2,
        Some("east") => 3,
        _ => 0,
    }
}

/// Direction helpers for exact Vanilla MC `StairBlock.getStairsShape` & horizontal connectors!
/// 0=north(-z), 1=south(+z), 2=west(-x), 3=east(+x)
fn dir_vec(f: u8) -> (i32, i32) {
    match f {
        0 => (0, -1),
        1 => (0, 1),
        2 => (-1, 0),
        _ => (1, 0),
    }
}
fn dir_cw(f: u8) -> u8 {
    match f {
        0 => 3, // N -> E
        3 => 1, // E -> S
        1 => 2, // S -> W
        _ => 0, // W -> N
    }
}
fn dir_ccw(f: u8) -> u8 {
    match f {
        0 => 2, // N -> W
        2 => 1, // W -> S
        1 => 3, // S -> E
        _ => 0, // E -> N
    }
}
fn dir_opp(f: u8) -> u8 {
    match f {
        0 => 1,
        1 => 0,
        2 => 3,
        _ => 2,
    }
}

fn is_waterloggable(
    base: &str,
    props: &[(String, String)],
    mod_props: Option<&BTreeMap<String, Vec<String>>>,
) -> bool {
    if let Some(mp) = mod_props {
        if !mp.contains_key("waterlogged") {
            return false;
        }
        if base.ends_with("_slab") && get_prop(props, "type") == Some("double") {
            return false;
        }
        return true;
    }
    if base.ends_with("_slab") {
        return get_prop(props, "type") != Some("double");
    }
    base.ends_with("_stairs")
        || base.ends_with("_wall")
        || base.ends_with("_fence")
        || base.ends_with("_pane")
        || base == "iron_bars"
        || base == "copper_bars"
        || base == "chain"
        || base == "iron_chain"
        || base.ends_with("_chain")
        || base == "lantern"
        || base == "soul_lantern"
        || base == "lightning_rod"
}

fn vals_has(props: &BTreeMap<String, Vec<String>>, key: &str, val: &str) -> bool {
    props.get(key).is_some_and(|vs| vs.iter().any(|v| v == val))
}

fn is_multiface_attach_block(base: &str) -> bool {
    base.contains("vine")
        || base.contains("lichen")
        || base.contains("barnacle")
        || base.contains("mushroom")
        || base.contains("shroom")
        || base.contains("flower_carpet")
        || base.contains("sculk_vein")
        || base.contains("petals")
        || base.contains("moss_carpet")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BoolConnMode {
    FencePaneLike, // connects to solid full cubes + same block + walls/fences/panes/railings/balconies/hedges
    SameBlockOnly, // e.g. mcwfurnitures:acacia_end_table (tables/sofas/furniture)
    PipeLike, // e.g. quark:encased_pipe / create:*_pipe / girder (6-way same-block or pipe/machine)
}

#[derive(Debug, Clone)]
enum ConnKind {
    None,
    StairCorner {
        has_half: bool,
        facing: u8,
        top: bool,
        family: u8, // 0=stair/roof, 1=gutter, 2=carpet/garland
    },
    WallLowTall {
        has_up: bool,
        has_tall: bool,
    },
    BoolConnect {
        mode: BoolConnMode,
        has_up_post: bool, // `up` without `down` (e.g. ultramarine:carved_wooden_railing)
        has_ud_6way: bool, // both `up` and `down` (e.g. quark:encased_pipe)
        has_extend: bool,  // quark:acacia_hedge
        has_fencepart: bool, // mcwfences:acorn_metal_fence (`top`/`bottom`)
    },
    McwBridgeDeck,
    McwBridgeStair {
        facing: u8,
    },
    McwTopRoof,
    WindowGrid2D {
        facing: u8,
    },
    HorizRow {
        prop_name: &'static str,
        facing: u8,
        single_val: &'static str, // "single" or "none"
        has_middle: bool,
        has_corners: bool, // "left_corner"/"right_corner"
        invert_lr: bool,   // true for Yuushya `pos=left/right` (left = closed ccw, open cw)
    },
    /// Create `metal_girder` (`x`, `z`, `top`, `bottom`)
    GirderXZ,
    /// Create `metal_girder_encased_shaft` (`axis`, `top`, `bottom`)
    GirderShaftVert,
    /// Create `fluid_tank` (`top`, `bottom`, `shape`)
    FluidTankStack,
    /// Yuushya 2D window/facade (`facing` + `pos=left/middle/right/none` + `ypos=bottom/middle/top/none`)
    YuushyaGrid2D {
        facing: u8,
    },
    /// Yuushya horizontal/3D compact (`xpos=east/middle/none/west`, `zpos=middle/none/north/south`, optional `ypos`)
    YuushyaGridXZ {
        has_ypos: bool,
    },
    AxisLeftRight {
        axis_x: bool,
    },
    VertStack {
        prop_name: &'static str,
        single_val: &'static str, // "base" or "single"
        bottom_val: &'static str, // "bottom" or "below"
        top_val: &'static str,    // "top" or "above"
        has_middle: bool,
        two_state_only: bool, // e.g. blinds `part=[top,bottom]`
    },
    AboveBelowBool, // e.g. mcwroofs:gutter_middle (`above`, `below`)
    CoffeeTable,    // mcwfurnitures:*_coffee_table (`connection=[center, with_leg]`)
    QuarkPost {
        axis: u8, // 0=x, 1=y, 2=z
    },
    DoorHalf {
        facing: u8,
    },
}

#[derive(Debug, Clone)]
struct PalPlan {
    head: String,
    is_mod: bool,
    waterloggable: bool,
    conn: ConnKind,
}

fn block_head(full_spec: &str) -> &str {
    full_spec.split('[').next().unwrap_or(full_spec)
}

fn classify_plan(vis: &BlockVisual, mod_props: Option<&BTreeMap<String, Vec<String>>>) -> PalPlan {
    let (head, cur_props) = parse_props(&vis.full_spec);
    let is_mod = !head.starts_with("minecraft:");
    let base = vis.base_name.as_str();
    let waterloggable = is_waterloggable(base, &cur_props, mod_props);

    let conn = if let Some(mp) = mod_props {
        // Property-driven classification using exact `blockstates/*.json` metadata from the mod JAR!
        let has_4dir = mp.contains_key("north")
            && mp.contains_key("south")
            && mp.contains_key("east")
            && mp.contains_key("west");

        if vals_has(mp, "connection", "middle_ns")
            && vals_has(mp, "connection", "middle_ew")
            && vals_has(mp, "connection", "corner_nw")
            && vals_has(mp, "connection", "side_n")
        {
            ConnKind::McwBridgeDeck
        } else if mp.contains_key("facing")
            && vals_has(mp, "connection", "base")
            && vals_has(mp, "connection", "double")
            && vals_has(mp, "connection", "left")
            && vals_has(mp, "connection", "right")
            && base.contains("bridge")
        {
            ConnKind::McwBridgeStair {
                facing: parse_facing_opt(&cur_props),
            }
        } else if vals_has(mp, "part", "pyramid")
            && vals_has(mp, "part", "switched_0")
            && vals_has(mp, "part", "switched_90")
            && vals_has(mp, "part", "four_way")
        {
            ConnKind::McwTopRoof
        } else if mp.contains_key("facing")
            && vals_has(mp, "part", "base")
            && vals_has(mp, "part", "top_l")
            && vals_has(mp, "part", "mid_l")
            && vals_has(mp, "part", "bot_l")
            && vals_has(mp, "part", "single_l")
        {
            ConnKind::WindowGrid2D {
                facing: parse_facing_opt(&cur_props),
            }
        } else if mp.contains_key("facing")
            && vals_has(mp, "shape", "inner_left")
            && vals_has(mp, "shape", "inner_right")
            && vals_has(mp, "shape", "outer_left")
            && vals_has(mp, "shape", "outer_right")
        {
            let has_half = vals_has(mp, "half", "top") && vals_has(mp, "half", "bottom");
            let family = if base.contains("gutter") {
                1
            } else if base.contains("carpet") || base.contains("garland") {
                2
            } else {
                0
            };
            ConnKind::StairCorner {
                has_half,
                facing: parse_facing_opt(&cur_props),
                top: matches!(get_prop(&cur_props, "half"), Some("top")),
                family,
            }
        } else if has_4dir && (vals_has(mp, "north", "low") || vals_has(mp, "north", "tall")) {
            ConnKind::WallLowTall {
                has_up: mp.contains_key("up"),
                has_tall: vals_has(mp, "north", "tall"),
            }
        } else if has_4dir
            && vals_has(mp, "north", "true")
            && !is_multiface_attach_block(base)
            && !base.ends_with("_fence_gate")
            && !base.ends_with("_gate")
        {
            let mode = if base.contains("table")
                || base.contains("desk")
                || base.contains("counter")
                || base.contains("cabinet")
                || base.contains("couch")
                || base.contains("sofa")
                || base.contains("bench")
                || base.contains("shelf")
            {
                BoolConnMode::SameBlockOnly
            } else if base.contains("pipe")
                || base.contains("tube")
                || base.contains("duct")
                || base.contains("cable")
                || base.contains("wire")
                || base.contains("conduit")
                || base.contains("girder")
                || base.contains("beam")
            {
                BoolConnMode::PipeLike
            } else {
                BoolConnMode::FencePaneLike
            };
            let has_up = vals_has(mp, "up", "true");
            let has_down = vals_has(mp, "down", "true");
            ConnKind::BoolConnect {
                mode,
                has_up_post: has_up && !has_down,
                has_ud_6way: has_up && has_down,
                has_extend: vals_has(mp, "extend", "true"),
                has_fencepart: vals_has(mp, "fencepart", "top")
                    && vals_has(mp, "fencepart", "bottom"),
            }
        } else if vals_has(mp, "x", "true")
            && vals_has(mp, "z", "true")
            && mp.contains_key("top")
            && mp.contains_key("bottom")
        {
            ConnKind::GirderXZ
        } else if mp.contains_key("axis")
            && vals_has(mp, "top", "true")
            && vals_has(mp, "bottom", "true")
            && base.contains("girder")
        {
            ConnKind::GirderShaftVert
        } else if vals_has(mp, "top", "true")
            && vals_has(mp, "bottom", "true")
            && vals_has(mp, "shape", "plain")
            && vals_has(mp, "shape", "window")
        {
            ConnKind::FluidTankStack
        } else if vals_has(mp, "xpos", "east")
            && vals_has(mp, "xpos", "west")
            && vals_has(mp, "zpos", "north")
            && vals_has(mp, "zpos", "south")
        {
            ConnKind::YuushyaGridXZ {
                has_ypos: vals_has(mp, "ypos", "top") && vals_has(mp, "ypos", "bottom"),
            }
        } else if mp.contains_key("facing")
            && vals_has(mp, "pos", "left")
            && vals_has(mp, "pos", "right")
            && vals_has(mp, "ypos", "top")
            && vals_has(mp, "ypos", "bottom")
        {
            ConnKind::YuushyaGrid2D {
                facing: parse_facing_opt(&cur_props),
            }
        } else if mp.contains_key("facing")
            && vals_has(mp, "pos", "left")
            && vals_has(mp, "pos", "right")
            && vals_has(mp, "pos", "none")
        {
            ConnKind::HorizRow {
                prop_name: "pos",
                facing: parse_facing_opt(&cur_props),
                single_val: "none",
                has_middle: vals_has(mp, "pos", "middle"),
                has_corners: false,
                invert_lr: true,
            }
        } else if !mp.contains_key("facing")
            && vals_has(mp, "pos", "top")
            && vals_has(mp, "pos", "bottom")
            && vals_has(mp, "pos", "none")
        {
            ConnKind::VertStack {
                prop_name: "pos",
                single_val: "none",
                bottom_val: "bottom",
                top_val: "top",
                has_middle: vals_has(mp, "pos", "middle"),
                two_state_only: false,
            }
        } else if mp.contains_key("axis")
            && mp.contains_key("connect_north")
            && mp.contains_key("connect_east")
            && mp.contains_key("connect_up")
        {
            let axis = match get_prop(&cur_props, "axis") {
                Some("x") => 0,
                Some("z") => 2,
                _ => 1,
            };
            ConnKind::QuarkPost { axis }
        } else if mp.contains_key("axis")
            && vals_has(mp, "left", "true")
            && vals_has(mp, "right", "true")
        {
            ConnKind::AxisLeftRight {
                axis_x: get_prop(&cur_props, "axis") != Some("z"),
            }
        } else if vals_has(mp, "above", "true") && vals_has(mp, "below", "true") {
            ConnKind::AboveBelowBool
        } else if vals_has(mp, "connection", "center") && vals_has(mp, "connection", "with_leg") {
            ConnKind::CoffeeTable
        } else if mp.contains_key("facing")
            && vals_has(mp, "connection", "left")
            && vals_has(mp, "connection", "right")
            && (vals_has(mp, "connection", "single") || vals_has(mp, "connection", "none"))
        {
            ConnKind::HorizRow {
                prop_name: "connection",
                facing: parse_facing_opt(&cur_props),
                single_val: if vals_has(mp, "connection", "single") {
                    "single"
                } else {
                    "none"
                },
                has_middle: vals_has(mp, "connection", "middle"),
                has_corners: vals_has(mp, "connection", "left_corner")
                    && vals_has(mp, "connection", "right_corner"),
                invert_lr: false,
            }
        } else if mp.contains_key("facing")
            && vals_has(mp, "shape", "left")
            && vals_has(mp, "shape", "right")
            && (vals_has(mp, "shape", "single") || vals_has(mp, "shape", "none"))
        {
            ConnKind::HorizRow {
                prop_name: "shape",
                facing: parse_facing_opt(&cur_props),
                single_val: if vals_has(mp, "shape", "single") {
                    "single"
                } else {
                    "none"
                },
                has_middle: vals_has(mp, "shape", "middle"),
                has_corners: vals_has(mp, "shape", "left_corner")
                    && vals_has(mp, "shape", "right_corner"),
                invert_lr: false,
            }
        } else if mp.contains_key("facing")
            && vals_has(mp, "tied", "left")
            && vals_has(mp, "tied", "right")
            && vals_has(mp, "tied", "none")
        {
            ConnKind::HorizRow {
                prop_name: "tied",
                facing: parse_facing_opt(&cur_props),
                single_val: if vals_has(mp, "tied", "single") {
                    "single"
                } else {
                    "none"
                },
                has_middle: false,
                has_corners: false,
                invert_lr: false,
            }
        } else if (vals_has(mp, "connection", "base") || vals_has(mp, "connection", "single"))
            && vals_has(mp, "connection", "top")
            && vals_has(mp, "connection", "bottom")
        {
            ConnKind::VertStack {
                prop_name: "connection",
                single_val: if vals_has(mp, "connection", "base") {
                    "base"
                } else {
                    "single"
                },
                bottom_val: "bottom",
                top_val: "top",
                has_middle: vals_has(mp, "connection", "middle"),
                two_state_only: false,
            }
        } else if (vals_has(mp, "part", "base") || vals_has(mp, "part", "single"))
            && ((vals_has(mp, "part", "top") && vals_has(mp, "part", "bottom"))
                || (vals_has(mp, "part", "above") && vals_has(mp, "part", "below")))
        {
            let above_below = vals_has(mp, "part", "above") && vals_has(mp, "part", "below");
            ConnKind::VertStack {
                prop_name: "part",
                single_val: if vals_has(mp, "part", "base") {
                    "base"
                } else {
                    "single"
                },
                bottom_val: if above_below { "below" } else { "bottom" },
                top_val: if above_below { "above" } else { "top" },
                has_middle: vals_has(mp, "part", "middle"),
                two_state_only: false,
            }
        } else if vals_has(mp, "part", "top")
            && vals_has(mp, "part", "bottom")
            && mp.get("part").is_some_and(|v| v.len() == 2)
        {
            ConnKind::VertStack {
                prop_name: "part",
                single_val: "top",
                bottom_val: "bottom",
                top_val: "top",
                has_middle: false,
                two_state_only: true,
            }
        } else if base.ends_with("_door")
            && vals_has(mp, "half", "lower")
            && vals_has(mp, "half", "upper")
        {
            ConnKind::DoorHalf {
                facing: parse_facing_opt(&cur_props),
            }
        } else {
            ConnKind::None
        }
    } else {
        // Vanilla (or unloaded external mod) fallback based on BlockShape!
        match vis.shape {
            BlockShape::Stair { facing, top, .. } => ConnKind::StairCorner {
                has_half: true,
                facing,
                top,
                family: 0,
            },
            BlockShape::WallPost => ConnKind::WallLowTall {
                has_up: true,
                has_tall: true,
            },
            BlockShape::FencePost | BlockShape::PaneThin if !base.ends_with("_fence_gate") => {
                ConnKind::BoolConnect {
                    mode: BoolConnMode::FencePaneLike,
                    has_up_post: false,
                    has_ud_6way: false,
                    has_extend: false,
                    has_fencepart: false,
                }
            }
            BlockShape::Door { facing, .. } => ConnKind::DoorHalf { facing },
            _ => ConnKind::None,
        }
    };

    PalPlan {
        head,
        is_mod,
        waterloggable,
        conn,
    }
}

/// MC 1.20.1 / 1.21.1 / 1.21.11 Universal Auto-Resolve Engine (Vanilla + NeoForge/Fabric/Forge Mods!):
/// 1. Forces all vanilla & modded `*_leaves` (declaring `persistent`) to `persistent=true`.
/// 2. Auto-joins stair & modded roof/gutter/awning/carpet corners (`outer_left`, `outer_right`, `inner_left`, `inner_right`, `straight`).
/// 3. Automatically sets `waterlogged=true` on underwater slabs/stairs/fences/walls/panes/chains/lanterns & waterloggable mod blocks.
/// 4. Connects walls (`none`/`low`/`tall` + `up`), fences, panes, hedges, balconies, railings, balustrades, pipes, Quark posts,
///    Macaw's bridges/roofs/windows/furniture/gutters, Ultramarine railings/tables, and 2-block-tall doors!
pub fn resolve_world(
    world: &mut World,
    bounds: Option<[i32; 6]>,
    auto_stairs: bool,
    auto_waterlog: bool,
    auto_leaves: bool,
) -> (ResolveReport, HashSet<(i32, i32)>) {
    let water_id = world.palette.get_or_insert("water");

    // Precompute leaves remap table
    let mut leaf_remap: HashMap<u16, u16> = HashMap::new();
    if auto_leaves {
        let n_pal = world.palette.id_to_vis.len();
        for id in 1..n_pal {
            let vis = world.palette.id_to_vis[id].clone();
            if vis.base_name.ends_with("_leaves")
                && world
                    .palette
                    .mod_block_allows_prop(&vis.full_spec, "persistent")
                    .unwrap_or(true)
            {
                let (head, mut props) = parse_props(&vis.full_spec);
                if get_prop(&props, "persistent") != Some("true") {
                    set_prop(&mut props, "persistent", "true");
                    let spec = build_spec(&head, props);
                    let nid = world.palette.get_or_insert(&spec);
                    leaf_remap.insert(id as u16, nid);
                }
            }
        }
    }

    // Precompute O(1) connection plans for EVERY palette ID in the world!
    let n_pal = world.palette.id_to_vis.len();
    let mut plans: Vec<PalPlan> = Vec::with_capacity(n_pal);
    for id in 0..n_pal {
        let vis = &world.palette.id_to_vis[id];
        if id == 0 {
            plans.push(PalPlan {
                head: "minecraft:air".into(),
                is_mod: false,
                waterloggable: false,
                conn: ConnKind::None,
            });
        } else {
            let mp = world.palette.mod_block_props(&vis.full_spec);
            plans.push(classify_plan(vis, mp));
        }
    }

    let get_plan = |id: u16| -> &PalPlan { plans.get(id as usize).unwrap_or(&plans[0]) };

    let connects_wall_fence = |my_id: u16, nb_id: u16| -> bool {
        if nb_id == 0 || nb_id == water_id {
            return false;
        }
        let mp = get_plan(my_id);
        let np = get_plan(nb_id);
        if np.head == mp.head {
            return true;
        }
        let my_vis = world.palette.vis(my_id);
        let nb_vis = world.palette.vis(nb_id);
        if nb_vis.is_full_cube {
            return true;
        }
        if crate::palette::shape_connects(my_vis.shape, nb_vis) {
            return true;
        }
        matches!(
            np.conn,
            ConnKind::WallLowTall { .. }
                | ConnKind::BoolConnect {
                    mode: BoolConnMode::FencePaneLike,
                    ..
                }
        ) || matches!(nb_vis.shape, BlockShape::FenceGate { .. })
    };

    // Collect candidate updates in a deterministic read pass!
    let mut updates: Vec<(i32, i32, i32, String)> = Vec::new();
    let mut stairs_joined = 0usize;
    let mut blocks_waterlogged = 0usize;
    let mut leaves_persisted = 0usize;
    let mut walls_connected = 0usize;
    let mut mod_blocks_connected = 0usize;

    let chunk_keys: Vec<(i32, i32)> = world.chunks.keys().copied().collect();
    for (cx, cz) in chunk_keys {
        if let Some([x0, _, z0, x1, _, z1]) = bounds {
            let bx0 = cx * 16;
            let bz0 = cz * 16;
            if bx0 + 15 < x0 || bx0 > x1 || bz0 + 15 < z0 || bz0 > z1 {
                continue;
            }
        }

        type SectionSnapshot = (i32, Vec<(usize, usize, usize, u16)>);
        let sections_copy: Vec<SectionSnapshot> = {
            let col = match world.chunks.get(&(cx, cz)) {
                Some(c) => c,
                None => continue,
            };
            let mut list = Vec::new();
            for (&sy, sec) in &col.sections {
                if sec.non_air == 0 {
                    continue;
                }
                let mut interesting = Vec::new();
                for ly in 0..16 {
                    for lz in 0..16 {
                        for lx in 0..16 {
                            let id = sec.blocks[sec_idx(lx, ly, lz)];
                            if id == 0 || id == water_id {
                                continue;
                            }
                            let p = get_plan(id);
                            if leaf_remap.contains_key(&id)
                                || (auto_waterlog && p.waterloggable)
                                || !matches!(p.conn, ConnKind::None)
                            {
                                interesting.push((lx, ly, lz, id));
                            }
                        }
                    }
                }
                if !interesting.is_empty() {
                    list.push((sy, interesting));
                }
            }
            list
        };

        for (sy, items) in sections_copy {
            for (lx, ly, lz, id) in items {
                let wx = cx * 16 + lx as i32;
                let wy = sy * 16 + ly as i32;
                let wz = cz * 16 + lz as i32;
                if let Some([x0, y0, z0, x1, y1, z1]) = bounds
                    && (wx < x0 || wx > x1 || wy < y0 || wy > y1 || wz < z0 || wz > z1)
                {
                    continue;
                }

                // 1. Leaves persistent=true
                if let Some(&nid) = leaf_remap.get(&id) {
                    let spec = world.palette.vis(nid).full_spec.clone();
                    updates.push((wx, wy, wz, spec));
                    leaves_persisted += 1;
                    continue;
                }

                let plan = get_plan(id);
                let vis = world.palette.vis(id).clone();
                let (head, mut props) = parse_props(&vis.full_spec);
                let mut changed = false;
                let mut mod_conn_hit = false;

                // 2. Underwater waterlogged=true check (honors mod blockstate declarations!)
                if auto_waterlog
                    && plan.waterloggable
                    && get_prop(&props, "waterlogged") != Some("true")
                {
                    let mut w_adj = 0u8;
                    for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                        if world.get_id(wx + dx, wy, wz + dz) == water_id {
                            w_adj += 1;
                        }
                    }
                    let w_above = world.get_id(wx, wy + 1, wz) == water_id;
                    if w_adj >= 2 || (w_above && w_adj >= 1) {
                        set_prop(&mut props, "waterlogged", "true");
                        blocks_waterlogged += 1;
                        changed = true;
                    }
                }

                // 3. Universal Vanilla + Modded Block Connection Solver!
                match plan.conn {
                    ConnKind::StairCorner {
                        has_half,
                        facing,
                        top,
                        family,
                    } if auto_stairs => {
                        let (fdx, fdz) = dir_vec(facing);
                        let front_p = get_plan(world.get_id(wx + fdx, wy, wz + fdz));
                        let back_p = get_plan(world.get_id(wx - fdx, wy, wz - fdz));

                        let mut new_shape = "straight";
                        if let ConnKind::StairCorner {
                            has_half: fh,
                            facing: ff,
                            top: ft,
                            family: ffam,
                        } = front_p.conn
                        {
                            let half_ok = !has_half || !fh || ft == top;
                            if ffam == family && half_ok && ff != facing && ff != dir_opp(facing) {
                                let (odx, odz) = dir_vec(dir_opp(ff));
                                let side_p = get_plan(world.get_id(wx + odx, wy, wz + odz));
                                let same_run = matches!(
                                    side_p.conn,
                                    ConnKind::StairCorner { has_half: sh, facing: sf, top: st, family: sfam }
                                    if sfam == family && sf == facing && (!has_half || !sh || st == top)
                                );
                                if !same_run {
                                    new_shape = if ff == dir_ccw(facing) {
                                        "outer_left"
                                    } else {
                                        "outer_right"
                                    };
                                }
                            }
                        }
                        if new_shape == "straight"
                            && let ConnKind::StairCorner {
                                has_half: bh,
                                facing: bf,
                                top: bt,
                                family: bfam,
                            } = back_p.conn
                        {
                            let half_ok = !has_half || !bh || bt == top;
                            if bfam == family && half_ok && bf != facing && bf != dir_opp(facing) {
                                let (sdx, sdz) = dir_vec(bf);
                                let side_p = get_plan(world.get_id(wx + sdx, wy, wz + sdz));
                                let same_run = matches!(
                                    side_p.conn,
                                    ConnKind::StairCorner { has_half: sh, facing: sf, top: st, family: sfam }
                                    if sfam == family && sf == facing && (!has_half || !sh || st == top)
                                );
                                if !same_run {
                                    new_shape = if bf == dir_ccw(facing) {
                                        "inner_left"
                                    } else {
                                        "inner_right"
                                    };
                                }
                            }
                        }

                        let cur_shape = get_prop(&props, "shape").unwrap_or("straight");
                        if cur_shape != new_shape {
                            set_prop(&mut props, "shape", new_shape);
                            stairs_joined += 1;
                            mod_conn_hit = plan.is_mod;
                            changed = true;
                        }
                    }

                    ConnKind::WallLowTall { has_up, has_tall } => {
                        let cn = connects_wall_fence(id, world.get_id(wx, wy, wz - 1));
                        let cs = connects_wall_fence(id, world.get_id(wx, wy, wz + 1));
                        let ce = connects_wall_fence(id, world.get_id(wx + 1, wy, wz));
                        let cw = connects_wall_fence(id, world.get_id(wx - 1, wy, wz));
                        let above_id = world.get_id(wx, wy + 1, wz);
                        let above_vis = world.palette.vis(above_id);
                        let above_plan = get_plan(above_id);
                        let above_solid = above_id != 0
                            && above_id != water_id
                            && (above_vis.is_full_cube
                                || matches!(above_plan.conn, ConnKind::WallLowTall { .. }));
                        let arm_val = |c: bool| -> &'static str {
                            if !c {
                                "none"
                            } else if has_tall && above_solid {
                                "tall"
                            } else {
                                "low"
                            }
                        };
                        let sn = arm_val(cn);
                        let ss = arm_val(cs);
                        let se = arm_val(ce);
                        let sw = arm_val(cw);
                        let straight_run = (cn && cs && !ce && !cw) || (ce && cw && !cn && !cs);
                        let su = if !straight_run
                            || (above_id != 0 && above_id != water_id && !above_vis.is_full_cube)
                        {
                            "true"
                        } else {
                            "false"
                        };
                        if get_prop(&props, "north") != Some(sn)
                            || get_prop(&props, "south") != Some(ss)
                            || get_prop(&props, "east") != Some(se)
                            || get_prop(&props, "west") != Some(sw)
                            || (has_up && get_prop(&props, "up") != Some(su))
                        {
                            set_prop(&mut props, "north", sn);
                            set_prop(&mut props, "south", ss);
                            set_prop(&mut props, "east", se);
                            set_prop(&mut props, "west", sw);
                            if has_up {
                                set_prop(&mut props, "up", su);
                            }
                            walls_connected += 1;
                            mod_conn_hit = plan.is_mod;
                            changed = true;
                        }
                    }

                    ConnKind::BoolConnect {
                        mode,
                        has_up_post,
                        has_ud_6way,
                        has_extend,
                        has_fencepart,
                    } => {
                        let nb_ok = |nb_id: u16| -> bool {
                            if nb_id == 0 || nb_id == water_id {
                                return false;
                            }
                            match mode {
                                BoolConnMode::FencePaneLike => connects_wall_fence(id, nb_id),
                                BoolConnMode::SameBlockOnly => get_plan(nb_id).head == plan.head,
                                BoolConnMode::PipeLike => {
                                    let np = get_plan(nb_id);
                                    np.head == plan.head
                                        || matches!(
                                            np.conn,
                                            ConnKind::BoolConnect {
                                                mode: BoolConnMode::PipeLike,
                                                ..
                                            }
                                        )
                                        || world.palette.vis(nb_id).base_name.contains("pipe")
                                        || world.palette.vis(nb_id).base_name.contains("tank")
                                        || world.palette.vis(nb_id).base_name.contains("pump")
                                        || world.palette.vis(nb_id).base_name.contains("valve")
                                        || world.palette.vis(nb_id).base_name.contains("spout")
                                        || world.palette.vis(nb_id).base_name.contains("drain")
                                        || world.palette.vis(nb_id).base_name.contains("basin")
                                        || world.palette.vis(nb_id).base_name.contains("boiler")
                                        || world
                                            .palette
                                            .vis(nb_id)
                                            .base_name
                                            .contains("steam_engine")
                                }
                            }
                        };
                        let bn = nb_ok(world.get_id(wx, wy, wz - 1));
                        let bs = nb_ok(world.get_id(wx, wy, wz + 1));
                        let be = nb_ok(world.get_id(wx + 1, wy, wz));
                        let bw = nb_ok(world.get_id(wx - 1, wy, wz));
                        let sn = if bn { "true" } else { "false" };
                        let ss = if bs { "true" } else { "false" };
                        let se = if be { "true" } else { "false" };
                        let sw = if bw { "true" } else { "false" };

                        let mut diff = get_prop(&props, "north") != Some(sn)
                            || get_prop(&props, "south") != Some(ss)
                            || get_prop(&props, "east") != Some(se)
                            || get_prop(&props, "west") != Some(sw);

                        let su_post = if !((bn && bs && !be && !bw) || (be && bw && !bn && !bs)) {
                            "true"
                        } else {
                            "false"
                        };
                        if has_up_post && get_prop(&props, "up") != Some(su_post) {
                            diff = true;
                        }

                        let (su_6, sd_6) = if has_ud_6way {
                            let bu = nb_ok(world.get_id(wx, wy + 1, wz));
                            let bd = nb_ok(world.get_id(wx, wy - 1, wz));
                            (
                                if bu { "true" } else { "false" },
                                if bd { "true" } else { "false" },
                            )
                        } else {
                            ("false", "false")
                        };
                        if has_ud_6way
                            && (get_prop(&props, "up") != Some(su_6)
                                || get_prop(&props, "down") != Some(sd_6))
                        {
                            diff = true;
                        }

                        let sext = if has_extend {
                            let below_id = world.get_id(wx, wy - 1, wz);
                            let below_base = &world.palette.vis(below_id).base_name;
                            if below_id != 0
                                && (get_plan(below_id).head == plan.head
                                    || below_base.contains("hedge")
                                    || below_base.ends_with("_fence")
                                    || below_base.ends_with("_wall")
                                    || below_base.ends_with("_log"))
                            {
                                "true"
                            } else {
                                "false"
                            }
                        } else {
                            "false"
                        };
                        if has_extend && get_prop(&props, "extend") != Some(sext) {
                            diff = true;
                        }

                        let sfpart = if has_fencepart {
                            let above_id = world.get_id(wx, wy + 1, wz);
                            if above_id != 0 && get_plan(above_id).head == plan.head {
                                "bottom"
                            } else {
                                "top"
                            }
                        } else {
                            "top"
                        };
                        if has_fencepart && get_prop(&props, "fencepart") != Some(sfpart) {
                            diff = true;
                        }

                        if diff {
                            set_prop(&mut props, "north", sn);
                            set_prop(&mut props, "south", ss);
                            set_prop(&mut props, "east", se);
                            set_prop(&mut props, "west", sw);
                            if has_up_post {
                                set_prop(&mut props, "up", su_post);
                            }
                            if has_ud_6way {
                                set_prop(&mut props, "up", su_6);
                                set_prop(&mut props, "down", sd_6);
                            }
                            if has_extend {
                                set_prop(&mut props, "extend", sext);
                            }
                            if has_fencepart {
                                set_prop(&mut props, "fencepart", sfpart);
                            }
                            walls_connected += 1;
                            mod_conn_hit = plan.is_mod;
                            changed = true;
                        }
                    }

                    ConnKind::McwBridgeDeck => {
                        let is_br = |nb_id: u16| -> bool {
                            nb_id != 0
                                && matches!(
                                    get_plan(nb_id).conn,
                                    ConnKind::McwBridgeDeck | ConnKind::McwBridgeStair { .. }
                                )
                        };
                        let cn = is_br(world.get_id(wx, wy, wz - 1));
                        let cs = is_br(world.get_id(wx, wy, wz + 1));
                        let ce = is_br(world.get_id(wx + 1, wy, wz));
                        let cw = is_br(world.get_id(wx - 1, wy, wz));
                        let new_conn = match (cn, cs, ce, cw) {
                            (true, true, true, true) => "base",
                            (false, true, true, true) => "side_n",
                            (true, false, true, true) => "side_s",
                            (true, true, false, true) => "side_e",
                            (true, true, true, false) => "side_w",
                            (false, true, true, false) => "corner_se",
                            (false, true, false, true) => "corner_sw",
                            (true, false, true, false) => "corner_ne",
                            (true, false, false, true) => "corner_nw",
                            (true, true, false, false)
                            | (true, false, false, false)
                            | (false, true, false, false) => "middle_ew",
                            (false, false, true, true)
                            | (false, false, true, false)
                            | (false, false, false, true) => "middle_ns",
                            (false, false, false, false) => "base",
                        };
                        if get_prop(&props, "connection") != Some(new_conn) {
                            set_prop(&mut props, "connection", new_conn);
                            mod_conn_hit = true;
                            changed = true;
                        }
                    }

                    ConnKind::McwBridgeStair { facing } => {
                        // Exact Macaw's bridge_stair orientation verified from parent/left.json & right.json:
                        // facing=east(3,y=0): local -X is W(-1,0), local +X is E(+1,0)
                        // facing=south(1,y=90): local -X is N(0,-1), local +X is S(0,+1)
                        // facing=west(2,y=180): local -X is E(+1,0), local +X is W(-1,0)
                        // facing=north(0,y=270): local -X is S(0,+1), local +X is N(0,-1)
                        let (lx_d, lz_d) = match facing {
                            3 => (-1, 0),
                            1 => (0, -1),
                            2 => (1, 0),
                            _ => (0, 1),
                        };
                        let same_st = |dx: i32, dz: i32| -> bool {
                            let nid = world.get_id(wx + dx, wy, wz + dz);
                            nid != 0
                                && matches!(get_plan(nid).conn, ConnKind::McwBridgeStair { facing: nf } if nf == facing)
                        };
                        let has_l = same_st(lx_d, lz_d);
                        let has_r = same_st(-lx_d, -lz_d);
                        let new_conn = match (has_l, has_r) {
                            (true, true) => "double", // model `base` (no side railings)
                            (false, true) => "left",  // railing on local -X only
                            (true, false) => "right", // railing on local +X only
                            (false, false) => "base", // model `double` (both side railings)
                        };
                        if get_prop(&props, "connection") != Some(new_conn) {
                            set_prop(&mut props, "connection", new_conn);
                            mod_conn_hit = true;
                            changed = true;
                        }
                    }

                    ConnKind::McwTopRoof => {
                        let is_tr = |nb_id: u16| -> bool {
                            nb_id != 0 && matches!(get_plan(nb_id).conn, ConnKind::McwTopRoof)
                        };
                        let cn = is_tr(world.get_id(wx, wy, wz - 1));
                        let cs = is_tr(world.get_id(wx, wy, wz + 1));
                        let ce = is_tr(world.get_id(wx + 1, wy, wz));
                        let cw = is_tr(world.get_id(wx - 1, wy, wz));
                        let new_part = match (cn, ce, cs, cw) {
                            (true, true, true, true) => "four_way",
                            (true, true, true, false) => "three_way_0",
                            (false, true, true, true) => "three_way_90",
                            (true, false, true, true) => "three_way_180",
                            (true, true, false, true) => "three_way_270",
                            (true, true, false, false) => "top_outer_0",
                            (false, true, true, false) => "top_outer_90",
                            (false, false, true, true) => "top_outer_180",
                            (true, false, false, true) => "top_outer_270",
                            (true, false, true, false) => "switched_0",
                            (false, true, false, true) => "switched_90",
                            (true, false, false, false) => "top_end_0",
                            (false, true, false, false) => "top_end_90",
                            (false, false, true, false) => "top_end_180",
                            (false, false, false, true) => "top_end_270",
                            (false, false, false, false) => "pyramid",
                        };
                        if get_prop(&props, "part") != Some(new_part) {
                            set_prop(&mut props, "part", new_part);
                            mod_conn_hit = true;
                            changed = true;
                        }
                    }

                    ConnKind::WindowGrid2D { facing } => {
                        let along_ew = facing == 0 || facing == 1;
                        let same_w = |dx: i32, dy: i32, dz: i32| -> bool {
                            let nid = world.get_id(wx + dx, wy + dy, wz + dz);
                            if nid == 0 {
                                return false;
                            }
                            let np = get_plan(nid);
                            np.head == plan.head
                                && matches!(np.conn, ConnKind::WindowGrid2D { facing: nf } if (nf == 0 || nf == 1) == along_ew)
                        };
                        // h_minus = West (-X) when facing N/S, North (-Z) when facing E/W
                        let (hm_dx, hm_dz) = if along_ew { (-1, 0) } else { (0, -1) };
                        let has_hm = same_w(hm_dx, 0, hm_dz);
                        let has_hp = same_w(-hm_dx, 0, -hm_dz);
                        let has_up = same_w(0, 1, 0);
                        let has_dn = same_w(0, -1, 0);
                        let new_part = match (has_up, has_dn, has_hm, has_hp) {
                            (false, false, false, false) => "base",
                            (false, true, false, false) => "top",
                            (true, true, false, false) => "middle",
                            (true, false, false, false) => "bottom",
                            (false, false, true, false) => "single_l",
                            (false, false, true, true) => "single_m",
                            (false, false, false, true) => "single_r",
                            (false, true, true, false) => "top_l",
                            (false, true, true, true) => "top_m",
                            (false, true, false, true) => "top_r",
                            (true, true, true, false) => "mid_l",
                            (true, true, true, true) => "mid_m",
                            (true, true, false, true) => "mid_r",
                            (true, false, true, false) => "bot_l",
                            (true, false, true, true) => "bot_m",
                            (true, false, false, true) => "bot_r",
                        };
                        if get_prop(&props, "part") != Some(new_part) {
                            set_prop(&mut props, "part", new_part);
                            mod_conn_hit = true;
                            changed = true;
                        }
                    }

                    ConnKind::HorizRow {
                        prop_name,
                        facing,
                        single_val,
                        has_middle,
                        has_corners,
                        invert_lr,
                    } => {
                        let (ldx, ldz) = dir_vec(dir_ccw(facing));
                        let (rdx, rdz) = dir_vec(dir_cw(facing));
                        let same_row = |dx: i32, dz: i32| -> bool {
                            let nid = world.get_id(wx + dx, wy, wz + dz);
                            if nid == 0 {
                                return false;
                            }
                            let np = get_plan(nid);
                            np.head == plan.head
                                && matches!(np.conn, ConnKind::HorizRow { facing: nf, .. } if nf == facing)
                        };
                        let conn_ccw = same_row(ldx, ldz);
                        let conn_cw = same_row(rdx, rdz);
                        let mut new_val = match (conn_ccw, conn_cw) {
                            (true, true) => {
                                if has_middle {
                                    "middle"
                                } else {
                                    single_val
                                }
                            }
                            (true, false) => {
                                if invert_lr {
                                    "right"
                                } else {
                                    "left"
                                }
                            }
                            (false, true) => {
                                if invert_lr {
                                    "left"
                                } else {
                                    "right"
                                }
                            }
                            (false, false) => single_val,
                        };
                        if has_corners
                            && (new_val == single_val || new_val == "left" || new_val == "right")
                        {
                            let (fdx, fdz) = dir_vec(facing);
                            let fid = world.get_id(wx + fdx, wy, wz + fdz);
                            if fid != 0
                                && get_plan(fid).head == plan.head
                                && let ConnKind::HorizRow { facing: ff, .. } = get_plan(fid).conn
                            {
                                if ff == dir_ccw(facing) {
                                    new_val = "left_corner";
                                } else if ff == dir_cw(facing) {
                                    new_val = "right_corner";
                                }
                            }
                        }
                        if get_prop(&props, prop_name) != Some(new_val) {
                            set_prop(&mut props, prop_name, new_val);
                            mod_conn_hit = true;
                            changed = true;
                        }
                    }

                    ConnKind::GirderXZ => {
                        let is_girder = |dx: i32, dy: i32, dz: i32| -> bool {
                            let nid = world.get_id(wx + dx, wy + dy, wz + dz);
                            if nid == 0 || nid == water_id {
                                return false;
                            }
                            let np = get_plan(nid);
                            np.head == plan.head
                                || matches!(np.conn, ConnKind::GirderXZ | ConnKind::GirderShaftVert)
                                || world.palette.vis(nid).base_name.contains("girder")
                        };
                        let is_vert_attach = |dy: i32| -> bool {
                            let nid = world.get_id(wx, wy + dy, wz);
                            if nid == 0 || nid == water_id {
                                return false;
                            }
                            let nv = world.palette.vis(nid);
                            nv.is_full_cube
                                || nv.base_name.contains("girder")
                                || matches!(
                                    get_plan(nid).conn,
                                    ConnKind::GirderXZ
                                        | ConnKind::GirderShaftVert
                                        | ConnKind::BoolConnect { .. }
                                        | ConnKind::WallLowTall { .. }
                                )
                                || matches!(
                                    nv.shape,
                                    BlockShape::WallPost
                                        | BlockShape::FencePost
                                        | BlockShape::PaneThin
                                )
                        };
                        let mut has_x = is_girder(-1, 0, 0) || is_girder(1, 0, 0);
                        let mut has_z = is_girder(0, 0, -1) || is_girder(0, 0, 1);
                        if !has_x && !has_z {
                            let sx_p = {
                                let nid = world.get_id(wx + 1, wy, wz);
                                nid != 0 && world.palette.vis(nid).is_full_cube
                            };
                            let sx_n = {
                                let nid = world.get_id(wx - 1, wy, wz);
                                nid != 0 && world.palette.vis(nid).is_full_cube
                            };
                            let sz_p = {
                                let nid = world.get_id(wx, wy, wz + 1);
                                nid != 0 && world.palette.vis(nid).is_full_cube
                            };
                            let sz_n = {
                                let nid = world.get_id(wx, wy, wz - 1);
                                nid != 0 && world.palette.vis(nid).is_full_cube
                            };
                            if sx_p && sx_n {
                                has_x = true;
                            } else if sz_p && sz_n {
                                has_z = true;
                            }
                        }
                        let sx = if has_x { "true" } else { "false" };
                        let sz = if has_z { "true" } else { "false" };
                        let st = if (has_x ^ has_z) && is_vert_attach(1) {
                            "true"
                        } else {
                            "false"
                        };
                        let sb = if (has_x ^ has_z) && is_vert_attach(-1) {
                            "true"
                        } else {
                            "false"
                        };
                        if get_prop(&props, "x") != Some(sx)
                            || get_prop(&props, "z") != Some(sz)
                            || get_prop(&props, "top") != Some(st)
                            || get_prop(&props, "bottom") != Some(sb)
                        {
                            set_prop(&mut props, "x", sx);
                            set_prop(&mut props, "z", sz);
                            set_prop(&mut props, "top", st);
                            set_prop(&mut props, "bottom", sb);
                            mod_conn_hit = true;
                            changed = true;
                        }
                    }

                    ConnKind::GirderShaftVert => {
                        let is_vert_attach = |dy: i32| -> bool {
                            let nid = world.get_id(wx, wy + dy, wz);
                            if nid == 0 || nid == water_id {
                                return false;
                            }
                            let nv = world.palette.vis(nid);
                            nv.is_full_cube || nv.base_name.contains("girder")
                        };
                        let st = if is_vert_attach(1) { "true" } else { "false" };
                        let sb = if is_vert_attach(-1) { "true" } else { "false" };
                        if get_prop(&props, "top") != Some(st)
                            || get_prop(&props, "bottom") != Some(sb)
                        {
                            set_prop(&mut props, "top", st);
                            set_prop(&mut props, "bottom", sb);
                            mod_conn_hit = true;
                            changed = true;
                        }
                    }

                    ConnKind::FluidTankStack => {
                        let same_up = {
                            let nid = world.get_id(wx, wy + 1, wz);
                            nid != 0 && get_plan(nid).head == plan.head
                        };
                        let same_dn = {
                            let nid = world.get_id(wx, wy - 1, wz);
                            nid != 0 && get_plan(nid).head == plan.head
                        };
                        let st = if same_up { "false" } else { "true" };
                        let sb = if same_dn { "false" } else { "true" };
                        if get_prop(&props, "top") != Some(st)
                            || get_prop(&props, "bottom") != Some(sb)
                        {
                            set_prop(&mut props, "top", st);
                            set_prop(&mut props, "bottom", sb);
                            mod_conn_hit = true;
                            changed = true;
                        }
                    }

                    ConnKind::YuushyaGrid2D { facing } => {
                        let (ldx, ldz) = dir_vec(dir_ccw(facing));
                        let (rdx, rdz) = dir_vec(dir_cw(facing));
                        let same_g = |dx: i32, dy: i32, dz: i32| -> bool {
                            let nid = world.get_id(wx + dx, wy + dy, wz + dz);
                            if nid == 0 {
                                return false;
                            }
                            let np = get_plan(nid);
                            np.head == plan.head
                                && matches!(np.conn, ConnKind::YuushyaGrid2D { facing: nf } if nf == facing)
                        };
                        let new_pos = match (same_g(ldx, 0, ldz), same_g(rdx, 0, rdz)) {
                            (true, true) => "middle",
                            (true, false) => "right",
                            (false, true) => "left",
                            (false, false) => "none",
                        };
                        let new_ypos = match (same_g(0, 1, 0), same_g(0, -1, 0)) {
                            (true, true) => "middle",
                            (true, false) => "bottom",
                            (false, true) => "top",
                            (false, false) => "none",
                        };
                        if get_prop(&props, "pos") != Some(new_pos)
                            || get_prop(&props, "ypos") != Some(new_ypos)
                        {
                            set_prop(&mut props, "pos", new_pos);
                            set_prop(&mut props, "ypos", new_ypos);
                            mod_conn_hit = true;
                            changed = true;
                        }
                    }

                    ConnKind::YuushyaGridXZ { has_ypos } => {
                        let same_b = |dx: i32, dy: i32, dz: i32| -> bool {
                            let nid = world.get_id(wx + dx, wy + dy, wz + dz);
                            nid != 0 && get_plan(nid).head == plan.head
                        };
                        let new_xp = match (same_b(-1, 0, 0), same_b(1, 0, 0)) {
                            (true, true) => "middle",
                            (true, false) => "east",
                            (false, true) => "west",
                            (false, false) => "none",
                        };
                        let new_zp = match (same_b(0, 0, -1), same_b(0, 0, 1)) {
                            (true, true) => "middle",
                            (true, false) => "south",
                            (false, true) => "north",
                            (false, false) => "none",
                        };
                        let new_yp = match (same_b(0, 1, 0), same_b(0, -1, 0)) {
                            (true, true) => "middle",
                            (true, false) => "bottom",
                            (false, true) => "top",
                            (false, false) => "none",
                        };
                        if get_prop(&props, "xpos") != Some(new_xp)
                            || get_prop(&props, "zpos") != Some(new_zp)
                            || (has_ypos && get_prop(&props, "ypos") != Some(new_yp))
                        {
                            set_prop(&mut props, "xpos", new_xp);
                            set_prop(&mut props, "zpos", new_zp);
                            if has_ypos {
                                set_prop(&mut props, "ypos", new_yp);
                            }
                            mod_conn_hit = true;
                            changed = true;
                        }
                    }

                    ConnKind::AxisLeftRight { axis_x } => {
                        // Ultramarine long_table: axis=x -> open -X is right=true, open +X is left=true!
                        let (dx, dz) = if axis_x { (1, 0) } else { (0, 1) };
                        let same_t = |ox: i32, oz: i32| -> bool {
                            let nid = world.get_id(wx + ox, wy, wz + oz);
                            nid != 0
                                && get_plan(nid).head == plan.head
                                && matches!(get_plan(nid).conn, ConnKind::AxisLeftRight { axis_x: ax } if ax == axis_x)
                        };
                        let has_pos = same_t(dx, dz);
                        let has_neg = same_t(-dx, -dz);
                        let sl = if has_pos { "true" } else { "false" };
                        let sr = if has_neg { "true" } else { "false" };
                        if get_prop(&props, "left") != Some(sl)
                            || get_prop(&props, "right") != Some(sr)
                        {
                            set_prop(&mut props, "left", sl);
                            set_prop(&mut props, "right", sr);
                            mod_conn_hit = true;
                            changed = true;
                        }
                    }

                    ConnKind::VertStack {
                        prop_name,
                        single_val,
                        bottom_val,
                        top_val,
                        has_middle,
                        two_state_only,
                    } => {
                        let above_id = world.get_id(wx, wy + 1, wz);
                        let below_id = world.get_id(wx, wy - 1, wz);
                        let has_up = above_id != 0 && get_plan(above_id).head == plan.head;
                        let has_dn = below_id != 0 && get_plan(below_id).head == plan.head;
                        let new_val = if two_state_only {
                            if has_up { bottom_val } else { top_val }
                        } else {
                            match (has_up, has_dn) {
                                (true, true) => {
                                    if has_middle {
                                        "middle"
                                    } else {
                                        bottom_val
                                    }
                                }
                                (true, false) => bottom_val,
                                (false, true) => top_val,
                                (false, false) => single_val,
                            }
                        };
                        if get_prop(&props, prop_name) != Some(new_val) {
                            set_prop(&mut props, prop_name, new_val);
                            mod_conn_hit = true;
                            changed = true;
                        }
                    }

                    ConnKind::AboveBelowBool => {
                        let is_same = |nb_id: u16| -> bool {
                            nb_id != 0
                                && (get_plan(nb_id).head == plan.head
                                    || world.palette.vis(nb_id).base_name.contains("gutter"))
                        };
                        let sa = if is_same(world.get_id(wx, wy + 1, wz)) {
                            "true"
                        } else {
                            "false"
                        };
                        let sb = if is_same(world.get_id(wx, wy - 1, wz)) {
                            "true"
                        } else {
                            "false"
                        };
                        if get_prop(&props, "above") != Some(sa)
                            || get_prop(&props, "below") != Some(sb)
                        {
                            set_prop(&mut props, "above", sa);
                            set_prop(&mut props, "below", sb);
                            mod_conn_hit = true;
                            changed = true;
                        }
                    }

                    ConnKind::CoffeeTable => {
                        let mut adj = 0u8;
                        for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                            let nid = world.get_id(wx + dx, wy, wz + dz);
                            if nid != 0 && get_plan(nid).head == plan.head {
                                adj += 1;
                            }
                        }
                        let nv = if adj >= 3 { "center" } else { "with_leg" };
                        if get_prop(&props, "connection") != Some(nv) {
                            set_prop(&mut props, "connection", nv);
                            mod_conn_hit = true;
                            changed = true;
                        }
                    }

                    ConnKind::QuarkPost { axis } => {
                        let dirs: [(&str, i32, i32, i32, bool); 6] = [
                            ("connect_north", 0, 0, -1, axis != 2),
                            ("connect_south", 0, 0, 1, axis != 2),
                            ("connect_west", -1, 0, 0, axis != 0),
                            ("connect_east", 1, 0, 0, axis != 0),
                            ("connect_up", 0, 1, 0, axis != 1),
                            ("connect_down", 0, -1, 0, axis != 1),
                        ];
                        let mut any_diff = false;
                        let mut vals_out: [(&str, &str); 6] = [("", "none"); 6];
                        for (idx, &(k, dx, dy, dz, perp)) in dirs.iter().enumerate() {
                            let v = if !perp {
                                "none"
                            } else {
                                let nid = world.get_id(wx + dx, wy + dy, wz + dz);
                                if nid == 0 {
                                    "none"
                                } else {
                                    let nb = &world.palette.vis(nid).base_name;
                                    if nb.contains("chain") {
                                        "chain"
                                    } else if matches!(
                                        get_plan(nid).conn,
                                        ConnKind::QuarkPost { .. }
                                    ) {
                                        "other_post"
                                    } else {
                                        "none"
                                    }
                                }
                            };
                            vals_out[idx] = (k, v);
                            if get_prop(&props, k).unwrap_or("none") != v {
                                any_diff = true;
                            }
                        }
                        if any_diff {
                            for (k, v) in vals_out {
                                set_prop(&mut props, k, v);
                            }
                            mod_conn_hit = true;
                            changed = true;
                        }
                    }

                    ConnKind::DoorHalf { facing } => {
                        let below_id = world.get_id(wx, wy - 1, wz);
                        if below_id != 0 && get_plan(below_id).head == plan.head {
                            let (_, bprops) = parse_props(&world.palette.vis(below_id).full_spec);
                            if get_prop(&bprops, "half").unwrap_or("lower") == "lower"
                                && get_prop(&props, "half") != Some("upper")
                            {
                                set_prop(&mut props, "half", "upper");
                                let f_str = match facing {
                                    1 => "south",
                                    2 => "west",
                                    3 => "east",
                                    _ => "north",
                                };
                                set_prop(
                                    &mut props,
                                    "facing",
                                    get_prop(&bprops, "facing").unwrap_or(f_str),
                                );
                                if let Some(h) = get_prop(&bprops, "hinge") {
                                    set_prop(&mut props, "hinge", h);
                                }
                                if let Some(o) = get_prop(&bprops, "open") {
                                    set_prop(&mut props, "open", o);
                                }
                                mod_conn_hit = plan.is_mod;
                                changed = true;
                            }
                        }
                    }

                    ConnKind::None | ConnKind::StairCorner { .. } => {}
                }

                if changed {
                    if mod_conn_hit {
                        mod_blocks_connected += 1;
                    }
                    updates.push((wx, wy, wz, build_spec(&head, props)));
                }
            }
        }
    }

    if updates.is_empty() {
        return (
            ResolveReport {
                stairs_joined: 0,
                blocks_waterlogged: 0,
                leaves_persisted: 0,
                walls_connected: 0,
                mod_blocks_connected: 0,
                roof_leaks_sealed: 0,
                seam_leaks_sealed: 0,
                junction_cavities_filled: 0,
                dirty_chunks: 0,
            },
            HashSet::new(),
        );
    }

    let _ = block_head;
    world.begin_tx("auto_resolve_mc12111", updates.len() > 50_000);
    for (wx, wy, wz, spec) in updates {
        let nid = world.palette.get_or_insert(&spec);
        world.set_id(wx, wy, wz, nid);
    }
    let dirty = world.commit_tx();
    let dirty_chunks = dirty.len();

    (
        ResolveReport {
            stairs_joined,
            blocks_waterlogged,
            leaves_persisted,
            walls_connected,
            mod_blocks_connected,
            roof_leaks_sealed: 0,
            seam_leaks_sealed: 0,
            junction_cavities_filled: 0,
            dirty_chunks,
        },
        dirty,
    )
}

pub struct ResolveOpts<'a> {
    pub bounds: Option<[i32; 6]>,
    pub auto_stairs: bool,
    pub auto_waterlog: bool,
    pub auto_leaves: bool,
    pub auto_seal_roof: bool,
    pub auto_seal_seams: bool,
    pub seal_block: &'a str,
}

/// Detect and auto-fill narrow enclosed dead-corner interstitial cavities trapped between adjacent
/// parametric building volumes (e.g. two abutting `hall_box` wings leaving a 1-2 block sealed slit
/// between overlapping walls/roofs).
///
/// Strict safety guardrails so genuine rooms, hallways, chimney flues, and underground terrain caves
/// are NEVER filled:
/// - Connected air pocket must be 100% sealed from exterior air (even traversing doors/gates) and
///   strictly inside the bounding volume.
/// - Footprint must be narrow (`min(span_x, span_z) <= 2`, `footprint_cols <= 12`, `span_y <= 16`,
///   `air_cells <= 96`).
/// - Zero adjacent doors, gates, glass/panes, ladders, lights, or functional furniture blocks.
/// - Majority surrounding wall block must be a full-cube structural architectural material (excluding
///   natural terrain blocks like dirt/grass/stone/sand/gravel/water/leaves).
pub fn fill_dead_junction_cavities(
    world: &mut World,
    bounds_opt: Option<[i32; 6]>,
) -> (usize, HashSet<(i32, i32)>) {
    let Some(raw_b) = bounds_opt.or_else(|| world.occupied_bounds()) else {
        return (0, HashSet::new());
    };
    let bx0 = raw_b[0] - 1;
    let by0 = raw_b[1].max(world.min_y_limit);
    let bz0 = raw_b[2] - 1;
    let bx1 = raw_b[3] + 1;
    let by1 = (raw_b[4] + 1).min(world.max_y_limit);
    let bz1 = raw_b[5] + 1;

    let nx = (bx1 - bx0 + 1).max(0) as usize;
    let ny = (by1 - by0 + 1).max(0) as usize;
    let nz = (bz1 - bz0 + 1).max(0) as usize;
    let total = nx.saturating_mul(ny).saturating_mul(nz);
    if nx < 5 || ny < 3 || nz < 5 || total > 1_800_000 {
        return (0, HashSet::new());
    }

    let idx = |lx: usize, ly: usize, lz: usize| -> usize { (ly * nz + lz) * nx + lx };
    // 0 = solid, 1 = air, 2 = passable portal (door/fence_gate)
    let mut cell_kind = vec![0u8; total];
    for ly in 0..ny {
        let wy = by0 + ly as i32;
        for lz in 0..nz {
            let wz = bz0 + lz as i32;
            for lx in 0..nx {
                let wx = bx0 + lx as i32;
                let id = world.get_id(wx, wy, wz);
                if id == 0 {
                    cell_kind[idx(lx, ly, lz)] = 1;
                } else {
                    let bn = world.palette.vis(id).base_name.as_str();
                    if bn.ends_with("_door") || bn.ends_with("_fence_gate") {
                        cell_kind[idx(lx, ly, lz)] = 2;
                    }
                }
            }
        }
    }

    // Flood-fill exterior air (traversing air + doors/gates so reachable rooms stay protected)
    let mut exterior = vec![false; total];
    let mut q: std::collections::VecDeque<(usize, usize, usize)> =
        std::collections::VecDeque::new();
    let mut enqueue_if_passable = |lx: usize, ly: usize, lz: usize| {
        let i = idx(lx, ly, lz);
        if cell_kind[i] != 0 && !exterior[i] {
            exterior[i] = true;
            q.push_back((lx, ly, lz));
        }
    };
    for ly in 0..ny {
        for lz in 0..nz {
            enqueue_if_passable(0, ly, lz);
            enqueue_if_passable(nx - 1, ly, lz);
        }
        for lx in 0..nx {
            enqueue_if_passable(lx, ly, 0);
            enqueue_if_passable(lx, ly, nz - 1);
        }
    }
    for lz in 0..nz {
        for lx in 0..nx {
            enqueue_if_passable(lx, ny - 1, lz);
            enqueue_if_passable(lx, 0, lz);
        }
    }
    while let Some((lx, ly, lz)) = q.pop_front() {
        for (dx, dy, dz) in [
            (1isize, 0isize, 0isize),
            (-1, 0, 0),
            (0, 1, 0),
            (0, -1, 0),
            (0, 0, 1),
            (0, 0, -1),
        ] {
            let nx_i = lx as isize + dx;
            let ny_i = ly as isize + dy;
            let nz_i = lz as isize + dz;
            if nx_i >= 0
                && nx_i < nx as isize
                && ny_i >= 0
                && ny_i < ny as isize
                && nz_i >= 0
                && nz_i < nz as isize
            {
                let (ux, uy, uz) = (nx_i as usize, ny_i as usize, nz_i as usize);
                let ni = idx(ux, uy, uz);
                if cell_kind[ni] != 0 && !exterior[ni] {
                    exterior[ni] = true;
                    q.push_back((ux, uy, uz));
                }
            }
        }
    }

    let is_excluded_adjacent = |bn: &str| -> bool {
        bn.contains("glass")
            || bn.ends_with("_pane")
            || bn.ends_with("_door")
            || bn.ends_with("_fence_gate")
            || bn == "ladder"
            || bn == "lantern"
            || bn == "soul_lantern"
            || bn.contains("torch")
            || bn.ends_with("_lamp")
            || bn == "glowstone"
            || bn == "sea_lantern"
            || bn == "shroomlight"
            || bn.ends_with("_bed")
            || bn == "chest"
            || bn == "barrel"
            || bn == "furnace"
            || bn == "crafting_table"
            || bn == "bookshelf"
    };
    let is_terrain_fill_material = |bn: &str| -> bool {
        matches!(
            bn,
            "dirt"
                | "grass_block"
                | "coarse_dirt"
                | "podzol"
                | "sand"
                | "red_sand"
                | "gravel"
                | "clay"
                | "bedrock"
                | "water"
                | "lava"
                | "snow_block"
        ) || bn.ends_with("_leaves")
    };

    // Extract connected components of enclosed air pockets
    let mut visited = vec![false; total];
    let mut fills: Vec<(i32, i32, i32, u16)> = Vec::new();
    for ly in 1..(ny - 1) {
        for lz in 1..(nz - 1) {
            for lx in 1..(nx - 1) {
                let start_i = idx(lx, ly, lz);
                if cell_kind[start_i] != 1 || exterior[start_i] || visited[start_i] {
                    continue;
                }
                let mut comp: Vec<(usize, usize, usize)> = Vec::new();
                let mut cq: std::collections::VecDeque<(usize, usize, usize)> =
                    std::collections::VecDeque::new();
                visited[start_i] = true;
                cq.push_back((lx, ly, lz));
                let mut oversize = false;
                while let Some((cx, cy, cz)) = cq.pop_front() {
                    comp.push((cx, cy, cz));
                    if comp.len() > 96 {
                        oversize = true;
                    }
                    for (dx, dy, dz) in [
                        (1isize, 0isize, 0isize),
                        (-1, 0, 0),
                        (0, 1, 0),
                        (0, -1, 0),
                        (0, 0, 1),
                        (0, 0, -1),
                    ] {
                        let ux = (cx as isize + dx) as usize;
                        let uy = (cy as isize + dy) as usize;
                        let uz = (cz as isize + dz) as usize;
                        if ux < nx && uy < ny && uz < nz {
                            let ni = idx(ux, uy, uz);
                            if cell_kind[ni] == 1 && !exterior[ni] && !visited[ni] {
                                visited[ni] = true;
                                cq.push_back((ux, uy, uz));
                            }
                        }
                    }
                }
                if oversize || comp.is_empty() {
                    continue;
                }
                let (mut x0, mut x1) = (usize::MAX, 0usize);
                let (mut y0, mut y1) = (usize::MAX, 0usize);
                let (mut z0, mut z1) = (usize::MAX, 0usize);
                let mut cols: HashSet<(usize, usize)> = HashSet::new();
                for &(cx, cy, cz) in &comp {
                    x0 = x0.min(cx);
                    x1 = x1.max(cx);
                    y0 = y0.min(cy);
                    y1 = y1.max(cy);
                    z0 = z0.min(cz);
                    z1 = z1.max(cz);
                    cols.insert((cx, cz));
                }
                let sx = x1 - x0 + 1;
                let sy = y1 - y0 + 1;
                let sz = z1 - z0 + 1;
                if sx.min(sz) > 2 || cols.len() > 12 || sy > 16 {
                    continue;
                }
                if x0 == 0 || x1 + 1 >= nx || y0 == 0 || y1 + 1 >= ny || z0 == 0 || z1 + 1 >= nz {
                    continue;
                }

                // Inspect surrounding 6-connected solid shell blocks
                let mut neighbor_counts: HashMap<u16, usize> = HashMap::new();
                let mut forbidden = false;
                for &(cx, cy, cz) in &comp {
                    for (dx, dy, dz) in [
                        (1isize, 0isize, 0isize),
                        (-1, 0, 0),
                        (0, 1, 0),
                        (0, -1, 0),
                        (0, 0, 1),
                        (0, 0, -1),
                    ] {
                        let wx = bx0 + cx as i32 + dx as i32;
                        let wy = by0 + cy as i32 + dy as i32;
                        let wz = bz0 + cz as i32 + dz as i32;
                        let nid = world.get_id(wx, wy, wz);
                        if nid == 0 {
                            continue;
                        }
                        let vis = world.palette.vis(nid);
                        let bn = vis.base_name.as_str();
                        if is_excluded_adjacent(bn) {
                            forbidden = true;
                            break;
                        }
                        if vis.shape == BlockShape::FullCube && !is_terrain_fill_material(bn) {
                            *neighbor_counts.entry(nid).or_insert(0) += 1;
                        }
                    }
                    if forbidden {
                        break;
                    }
                }
                if forbidden {
                    continue;
                }
                let Some((fill_id, fill_votes)) =
                    neighbor_counts.into_iter().max_by_key(|&(_, cnt)| cnt)
                else {
                    continue;
                };
                if fill_votes < 4 {
                    continue;
                }
                for (cx, cy, cz) in comp {
                    fills.push((bx0 + cx as i32, by0 + cy as i32, bz0 + cz as i32, fill_id));
                }
            }
        }
    }

    let mut dirty = HashSet::new();
    for &(wx, wy, wz, fid) in &fills {
        world.set_id(wx, wy, wz, fid);
        dirty.insert((wx.div_euclid(16), wz.div_euclid(16)));
    }
    (fills.len(), dirty)
}

/// v1.0.10 Extended Auto-Resolve + Optional Watertight Roof/Seam Enclosure Sealing!
pub fn resolve_world_v1010(
    world: &mut World,
    opts: &ResolveOpts<'_>,
) -> (ResolveReport, HashSet<(i32, i32)>) {
    let ResolveOpts {
        bounds,
        auto_stairs,
        auto_waterlog,
        auto_leaves,
        auto_seal_roof,
        auto_seal_seams,
        seal_block,
    } = *opts;
    let (mut rep, mut dirty) =
        resolve_world(world, bounds, auto_stairs, auto_waterlog, auto_leaves);
    if auto_seal_roof || auto_seal_seams {
        world.begin_tx("auto_seal_enclosure_v1010", false);
        let (r_sealed, s_sealed, seal_dirty) = crate::enclosure::seal_world_enclosure(
            world,
            bounds,
            auto_seal_roof,
            auto_seal_seams,
            seal_block,
        );
        let (j_filled, j_dirty) = if auto_seal_seams {
            fill_dead_junction_cavities(world, bounds)
        } else {
            (0, HashSet::new())
        };
        let tx_dirty = world.commit_tx();
        dirty.extend(seal_dirty);
        dirty.extend(j_dirty);
        dirty.extend(tx_dirty);
        rep.roof_leaks_sealed = r_sealed;
        rep.seam_leaks_sealed = s_sealed;
        rep.junction_cavities_filled = j_filled;
        rep.dirty_chunks = dirty.len();
    }
    (rep, dirty)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mods::ModRegistry;
    use std::fs;
    use std::path::Path;

    #[test]
    fn test_mod_block_connections_and_real_mcw_ultramarine_quark() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let tmp_mods = std::env::temp_dir().join("ouranix_test_resolve_mods");
        let _ = fs::remove_dir_all(&tmp_mods);
        fs::create_dir_all(&tmp_mods).unwrap();
        let mut reg = ModRegistry::init(assets.clone(), tmp_mods.clone());

        let real_mods_dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("Reference");
        let has_real = real_mods_dir.is_dir()
            && real_mods_dir
                .join("mcw-roofs-2.3.2-mc1.21.1neoforge.jar")
                .is_file()
            && real_mods_dir
                .join("mcw-bridges-3.1.2-mc1.21.1neoforge.jar")
                .is_file()
            && real_mods_dir
                .join("mcw-mcwfences-1.2.1-mc1.21.1neoforge.jar")
                .is_file()
            && real_mods_dir
                .join("mcw-mcwwindows-2.4.2-mc1.21.1neoforge.jar")
                .is_file()
            && real_mods_dir
                .join("mcw-furniture-3.4.1-mc1.21.1neoforge.jar")
                .is_file()
            && real_mods_dir
                .join("mcw-mcwstairs-1.0.2-mc1.21.1neoforge.jar")
                .is_file()
            && real_mods_dir.join("ultramarine-1.21.1-0.7.jar").is_file()
            && real_mods_dir.join("Quark-4.1-489.jar").is_file();

        if !has_real {
            let _ = fs::remove_dir_all(&tmp_mods);
            return;
        }

        for jar in [
            "mcw-roofs-2.3.2-mc1.21.1neoforge.jar",
            "mcw-bridges-3.1.2-mc1.21.1neoforge.jar",
            "mcw-mcwfences-1.2.1-mc1.21.1neoforge.jar",
            "mcw-mcwwindows-2.4.2-mc1.21.1neoforge.jar",
            "mcw-furniture-3.4.1-mc1.21.1neoforge.jar",
            "mcw-mcwstairs-1.0.2-mc1.21.1neoforge.jar",
            "ultramarine-1.21.1-0.7.jar",
            "Quark-4.1-489.jar",
        ] {
            let bytes = fs::read(real_mods_dir.join(jar)).unwrap();
            reg.import_jar_bytes(&bytes, jar).unwrap();
        }

        let mut w = World::new(&assets);
        w.palette.sync_from_mods(&reg);

        // 1. Macaw's Lower Roof outer corner!
        let r_n = w
            .palette
            .get_or_insert("mcwroofs:acacia_lower_roof[facing=north]");
        let r_w = w
            .palette
            .get_or_insert("mcwroofs:acacia_lower_roof[facing=west]");
        w.set_id(0, 64, 0, r_n);
        w.set_id(0, 64, -1, r_w);

        // 2. Macaw's Top Roof E-W ridge (3 blocks)
        let tr = w.palette.get_or_insert("mcwroofs:acacia_planks_top_roof");
        w.set_id(5, 64, 0, tr);
        w.set_id(6, 64, 0, tr);
        w.set_id(7, 64, 0, tr);

        // 3. Macaw's Bridge middle (E-W 3 blocks)
        let br = w
            .palette
            .get_or_insert("mcwbridges:acacia_log_bridge_middle");
        w.set_id(10, 64, 0, br);
        w.set_id(11, 64, 0, br);
        w.set_id(12, 64, 0, br);

        // 4. Macaw's Grass-Topped Wall (boolean 4-way, NO `up` property!)
        let gw = w
            .palette
            .get_or_insert("mcwfences:andesite_grass_topped_wall");
        w.set_id(15, 64, 0, gw);
        w.set_id(16, 64, 0, gw);

        // 5. Macaw's Acorn Metal Fence stacked 2 high (`fencepart=bottom`/`top` + east/west!)
        let af = w.palette.get_or_insert("mcwfences:acorn_metal_fence");
        w.set_id(20, 64, 0, af);
        w.set_id(21, 64, 0, af);
        w.set_id(20, 65, 0, af);

        // 6. Ultramarine Carved Wooden Railing (3 in E-W row -> middle has up=false, ends up=true!)
        let ur = w.palette.get_or_insert("ultramarine:carved_wooden_railing");
        w.set_id(25, 64, 0, ur);
        w.set_id(26, 64, 0, ur);
        w.set_id(27, 64, 0, ur);

        // 7. Macaw's 2x2 Resizable Plank Window
        let pw = w
            .palette
            .get_or_insert("mcwwindows:acacia_plank_window[facing=north]");
        w.set_id(30, 64, 0, pw);
        w.set_id(31, 64, 0, pw);
        w.set_id(30, 65, 0, pw);
        w.set_id(31, 65, 0, pw);

        // 8. Macaw's Bookshelf Drawer horizontal 3-row
        let bd = w
            .palette
            .get_or_insert("mcwfurnitures:acacia_bookshelf_drawer[facing=south]");
        w.set_id(35, 64, 0, bd);
        w.set_id(36, 64, 0, bd);
        w.set_id(37, 64, 0, bd);

        // 9. Quark Acacia Hedge stacked 2 high (`extend=true` on top, `east/west=true`!)
        let qh = w.palette.get_or_insert("quark:acacia_hedge");
        w.set_id(40, 64, 0, qh);
        w.set_id(40, 65, 0, qh);
        w.set_id(41, 65, 0, qh);

        // 10. Ultramarine Black Brick Wall with solid stone directly above -> `tall`!
        let uw = w.palette.get_or_insert("ultramarine:black_brick_wall");
        let st = w.palette.get_or_insert("stone_bricks");
        w.set_id(45, 64, 0, uw);
        w.set_id(46, 64, 0, uw);
        w.set_id(45, 65, 0, st);

        let (rep, _) = resolve_world(&mut w, None, true, true, true);
        assert!(
            rep.mod_blocks_connected >= 15,
            "Expected >=15 modded blocks resolved, got {:?}",
            rep
        );

        let sp = |x, y, z| w.palette.vis(w.get_id(x, y, z)).full_spec.clone();
        assert!(
            sp(0, 64, 0).contains("shape=outer_left"),
            "Roof corner failed: {}",
            sp(0, 64, 0)
        );
        assert!(
            sp(5, 64, 0).contains("part=top_end_90"),
            "Top roof end W failed: {}",
            sp(5, 64, 0)
        );
        assert!(
            sp(6, 64, 0).contains("part=switched_90"),
            "Top roof mid failed: {}",
            sp(6, 64, 0)
        );
        assert!(
            sp(7, 64, 0).contains("part=top_end_270"),
            "Top roof end E failed: {}",
            sp(7, 64, 0)
        );
        assert!(
            sp(11, 64, 0).contains("connection=middle_ns"),
            "Bridge middle failed: {}",
            sp(11, 64, 0)
        );
        assert!(
            sp(15, 64, 0).contains("east=true") && !sp(15, 64, 0).contains("up="),
            "Grass wall failed: {}",
            sp(15, 64, 0)
        );
        assert!(
            sp(20, 64, 0).contains("fencepart=bottom") && sp(20, 64, 0).contains("east=true"),
            "Acorn bottom failed: {}",
            sp(20, 64, 0)
        );
        assert!(
            sp(20, 65, 0).contains("fencepart=top"),
            "Acorn top failed: {}",
            sp(20, 65, 0)
        );
        assert!(
            sp(26, 64, 0).contains("east=true")
                && sp(26, 64, 0).contains("west=true")
                && sp(26, 64, 0).contains("up=false"),
            "Ultramarine railing mid failed: {}",
            sp(26, 64, 0)
        );
        assert!(
            sp(25, 64, 0).contains("up=true"),
            "Ultramarine railing end failed: {}",
            sp(25, 64, 0)
        );
        assert!(
            sp(30, 64, 0).contains("part=bot_r"),
            "Plank window BL failed: {}",
            sp(30, 64, 0)
        );
        assert!(
            sp(31, 65, 0).contains("part=top_l"),
            "Plank window TR failed: {}",
            sp(31, 65, 0)
        );
        assert!(
            sp(35, 64, 0).contains("connection=left"),
            "Drawer left failed: {}",
            sp(35, 64, 0)
        );
        assert!(
            sp(36, 64, 0).contains("connection=middle"),
            "Drawer mid failed: {}",
            sp(36, 64, 0)
        );
        assert!(
            sp(37, 64, 0).contains("connection=right"),
            "Drawer right failed: {}",
            sp(37, 64, 0)
        );
        assert!(
            sp(40, 65, 0).contains("extend=true") && sp(40, 65, 0).contains("east=true"),
            "Quark hedge failed: {}",
            sp(40, 65, 0)
        );
        assert!(
            sp(45, 64, 0).contains("east=tall"),
            "Ultramarine wall tall failed: {}",
            sp(45, 64, 0)
        );

        let _ = fs::remove_dir_all(&tmp_mods);
    }

    #[test]
    fn test_resolve_world_fills_dead_junction_cavity_without_touching_real_rooms() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let mut w = World::new(&assets);
        let sb = w.palette.get_or_insert("stone_bricks");
        // Volume A: solid-walled 7x6x7 room at x=[0..=6], y=[64..=69], z=[0..=6] with open south door
        for x in 0..=6 {
            for y in 64..=69 {
                for z in 0..=6 {
                    if x == 0 || x == 6 || y == 64 || y == 69 || z == 0 || z == 6 {
                        w.set_id(x, y, z, sb);
                    }
                }
            }
        }
        w.set_id(3, 65, 6, 0);
        w.set_id(3, 66, 6, 0);

        // Volume B abutting A across a 1-block sealed dead-corner slit at x=7, y=[65..=68], z=[2..=4] (12 air voxels)
        for x in 8..=14 {
            for y in 64..=69 {
                for z in 0..=6 {
                    if x == 8 || x == 14 || y == 64 || y == 69 || z == 0 || z == 6 {
                        w.set_id(x, y, z, sb);
                    }
                }
            }
        }
        w.set_id(11, 65, 6, 0);
        w.set_id(11, 66, 6, 0);
        // Cap the dead interstitial slit top, bottom, north, south so it is completely enclosed between A & B
        for y in 64..=69 {
            w.set_id(7, y, 1, sb);
            w.set_id(7, y, 5, sb);
        }
        for z in 1..=5 {
            w.set_id(7, 64, z, sb);
            w.set_id(7, 69, z, sb);
        }
        assert_eq!(w.get_id(7, 66, 3), 0, "Precondition: dead slit is air");

        let (rep, _dirty) = resolve_world_v1010(
            &mut w,
            &ResolveOpts {
                bounds: Some([-1, 63, -1, 15, 70, 7]),
                auto_stairs: false,
                auto_waterlog: false,
                auto_leaves: false,
                auto_seal_roof: false,
                auto_seal_seams: true,
                seal_block: "stone_bricks",
            },
        );
        assert_eq!(
            rep.junction_cavities_filled, 12,
            "Expected all 12 dead-corner slit cells to be filled: {:?}",
            rep
        );
        for y in 65..=68 {
            for z in 2..=4 {
                assert_eq!(
                    w.get_id(7, y, z),
                    sb,
                    "Dead junction slit cell (7,{},{}) should be filled with surrounding stone_bricks",
                    y,
                    z
                );
            }
        }
        // Real rooms A & B must stay 100% hollow air!
        assert_eq!(w.get_id(3, 66, 3), 0, "Room A interior must stay hollow");
        assert_eq!(w.get_id(11, 66, 3), 0, "Room B interior must stay hollow");
    }
}
