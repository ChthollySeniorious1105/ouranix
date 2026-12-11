use super::stairs_truss::detect_interior_footprint;
use super::*;

pub(super) fn parse_bounds_from_args(args: &Value) -> [i32; 6] {
    if let Some(arr) = args.get("bounds").and_then(|v| v.as_array())
        && arr.len() >= 6
    {
        let x0 = arr[0].as_i64().unwrap_or(0) as i32;
        let y0 = arr[1].as_i64().unwrap_or(64) as i32;
        let z0 = arr[2].as_i64().unwrap_or(0) as i32;
        let x1 = arr[3].as_i64().unwrap_or(x0 as i64 + 14) as i32;
        let y1 = arr[4].as_i64().unwrap_or(y0 as i64 + 12) as i32;
        let z1 = arr[5].as_i64().unwrap_or(z0 as i64 + 14) as i32;
        return [
            x0.min(x1),
            y0.min(y1),
            z0.min(z1),
            x0.max(x1),
            y0.max(y1),
            z0.max(z1),
        ];
    }
    let cx = j_i32(args, "cx", 0);
    let cz = j_i32(args, "cz", 0);
    let y0 = j_i32(args, "y", 64);
    let w = j_i32(args, "w", 16).max(4);
    let h = j_i32(args, "h", 14).max(4);
    let d = j_i32(args, "d", 14).max(4);
    [
        cx - w / 2,
        y0,
        cz - d / 2,
        cx + (w - 1) / 2,
        y0 + h,
        cz + (d - 1) / 2,
    ]
}

/// General-purpose Interior Structural & Semantic Furnishing Engine (v1.1.3):
/// Automatically fits enclosure-respecting floor slabs, rhythmic load-bearing columns,
/// a headroom-verified spiral/switchback/straight staircase, exposed roof trusses,
/// AND optional semantic room furnishing (`furnish: true` / `room_type` / `story_rooms`:
/// `main_hall` | `teahouse` | `library` | `bedroom` | `tavern` | `workshop` | `auto`)
/// with doorway/staircase clearance protection so `0.6x1.8` player walkability stays 100% intact!
pub fn build_interior_structure(world: &mut World, args: &Value) {
    let _ = build_interior_structure_with_report(world, args);
}

#[derive(Clone)]
pub(super) struct InteriorPalette {
    planks: u16,
    stairs_n: u16,
    stairs_e: u16,
    stairs_w: u16,
    stairs_top_n: u16,
    stairs_top_e: u16,
    stairs_top_w: u16,
    slab_top: u16,
    slab_bot: u16,
    fence: u16,
    trap_s_open: u16,
    trap_top: u16,
    plate: u16,
    carpet_main: u16,
    carpet_trim: u16,
    banner_s: u16,
    bed_head_n: u16,
    bed_foot_n: u16,
    bookshelf: u16,
    chiseled_shelf: u16,
    lectern_s: u16,
    barrel: u16,
    chest: u16,
    decorated_pot: u16,
    flower_pot: u16,
    potted_bamboo: u16,
    potted_azalea: u16,
    candle_2: u16,
    candle_1: u16,
    lantern_hang: u16,
    lantern_stand: u16,
    chain_y: u16,
    brick_stairs_top_s: u16,
    smoker_lit_s: u16,
    furnace_lit_s: u16,
    campfire_lit: u16,
    cauldron_water: u16,
    crafting_table: u16,
    anvil: u16,
    cartography: u16,
    brewing_stand: u16,
    iron_bars: u16,
    azalea_leaves: u16,
}

pub(super) fn infer_wood_family(args: &Value) -> String {
    if let Some(w) = args
        .get("wood")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
    {
        return w.to_lowercase();
    }
    let floor = j_str(args, "floor", "spruce_planks").to_lowercase();
    for fam in [
        "dark_oak", "pale_oak", "spruce", "oak", "birch", "jungle", "acacia", "mangrove", "cherry",
        "bamboo", "crimson", "warped",
    ] {
        if floor.contains(fam) {
            return fam.to_string();
        }
    }
    "dark_oak".to_string()
}

pub(super) fn build_interior_palette(
    world: &mut World,
    args: &Value,
    room_type: &str,
) -> InteriorPalette {
    let wood = infer_wood_family(args);
    let accent = args
        .get("accent_color")
        .and_then(|v| v.as_str())
        .map(|s| s.to_lowercase())
        .unwrap_or_else(|| match room_type {
            "teahouse" => "cyan".to_string(),
            "library" | "study" | "academy" => "brown".to_string(),
            "bedroom" | "chamber" => "red".to_string(),
            "tavern" | "dining" | "inn" => "orange".to_string(),
            "workshop" | "kitchen" | "forge" => "gray".to_string(),
            _ => "red".to_string(),
        });
    let trim_col = match accent.as_str() {
        "red" => "yellow",
        "cyan" => "light_gray",
        "brown" => "white",
        "orange" => "brown",
        "blue" => "light_gray",
        _ => "brown",
    };
    let bed_col = match accent.as_str() {
        "cyan" | "blue" => "cyan",
        "green" => "green",
        "white" | "light_gray" => "white",
        _ => "red",
    };
    let mut g = |s: &str| world.palette.get_or_insert(s);
    let planks = g(&format!("{}_planks", wood));
    let stairs_n = g(&format!("{}_stairs[facing=north,half=bottom]", wood));
    let stairs_e = g(&format!("{}_stairs[facing=east,half=bottom]", wood));
    let stairs_w = g(&format!("{}_stairs[facing=west,half=bottom]", wood));
    let stairs_top_n = g(&format!("{}_stairs[facing=north,half=top]", wood));
    let stairs_top_e = g(&format!("{}_stairs[facing=east,half=top]", wood));
    let stairs_top_w = g(&format!("{}_stairs[facing=west,half=top]", wood));
    let slab_top = g(&format!("{}_slab[type=top]", wood));
    let slab_bot = g(&format!("{}_slab[type=bottom]", wood));
    let fence = g(&format!("{}_fence", wood));
    let trap_s_open = g(&format!(
        "{}_trapdoor[facing=south,half=bottom,open=true]",
        wood
    ));
    let trap_top = g(&format!(
        "{}_trapdoor[facing=south,half=top,open=false]",
        wood
    ));
    let plate = g(&format!("{}_pressure_plate", wood));
    let carpet_main = g(&format!("{}_carpet", accent));
    let carpet_trim = g(&format!("{}_carpet", trim_col));
    let banner_s = g(&format!("{}_wall_banner[facing=south]", accent));
    let bed_head_n = g(&format!("{}_bed[facing=north,part=head]", bed_col));
    let bed_foot_n = g(&format!("{}_bed[facing=north,part=foot]", bed_col));

    InteriorPalette {
        planks,
        stairs_n,
        stairs_e,
        stairs_w,
        stairs_top_n,
        stairs_top_e,
        stairs_top_w,
        slab_top,
        slab_bot,
        fence,
        trap_s_open,
        trap_top,
        plate,
        carpet_main,
        carpet_trim,
        banner_s,
        bed_head_n,
        bed_foot_n,
        bookshelf: g("bookshelf"),
        chiseled_shelf: g("chiseled_bookshelf[facing=south]"),
        lectern_s: g("lectern[facing=south]"),
        barrel: g("barrel[facing=up]"),
        chest: g("chest[facing=south]"),
        decorated_pot: g("decorated_pot"),
        flower_pot: g("flower_pot"),
        potted_bamboo: g("potted_bamboo"),
        potted_azalea: g("potted_azalea_bush"),
        candle_2: g("candle[candles=2,lit=true]"),
        candle_1: g("candle[candles=1,lit=true]"),
        lantern_hang: g("lantern[hanging=true]"),
        lantern_stand: g("lantern[hanging=false]"),
        chain_y: g("iron_chain[axis=y]"),
        brick_stairs_top_s: g("brick_stairs[facing=south,half=top]"),
        smoker_lit_s: g("smoker[facing=south,lit=true]"),
        furnace_lit_s: g("furnace[facing=south,lit=true]"),
        campfire_lit: g("campfire[lit=true]"),
        cauldron_water: g("water_cauldron[level=3]"),
        crafting_table: g("crafting_table"),
        anvil: g("anvil[facing=south]"),
        cartography: g("cartography_table"),
        brewing_stand: g("brewing_stand"),
        iron_bars: g("iron_bars"),
        azalea_leaves: g("flowering_azalea_leaves[persistent=true]"),
    }
}

/// Normalize bilingual room type keywords to canonical semantic archetypes.
pub(super) fn normalize_room_type(raw: &str, story_idx: usize, span_min: i32) -> &'static str {
    let s = raw.trim().to_lowercase();
    if s.is_empty() || s == "auto" {
        return match story_idx {
            0 => {
                if span_min >= 11 {
                    "main_hall"
                } else {
                    "teahouse"
                }
            }
            1 => "library",
            _ => "bedroom",
        };
    }
    if s.contains("tea") || s.contains("茶") || s.contains("cafe") {
        "teahouse"
    } else if s.contains("hall")
        || s.contains("正堂")
        || s.contains("大殿")
        || s.contains("厅堂")
        || s.contains("shrine")
        || s.contains("temple")
    {
        "main_hall"
    } else if s.contains("lib")
        || s.contains("study")
        || s.contains("acad")
        || s.contains("书")
        || s.contains("斋")
        || s.contains("藏经")
    {
        "library"
    } else if s.contains("bed")
        || s.contains("chamber")
        || s.contains("卧")
        || s.contains("寝")
        || s.contains("闺")
    {
        "bedroom"
    } else if s.contains("tavern")
        || s.contains("inn")
        || s.contains("dining")
        || s.contains("酒")
        || s.contains("客栈")
        || s.contains("宴")
    {
        "tavern"
    } else if s.contains("work")
        || s.contains("forge")
        || s.contains("kitchen")
        || s.contains("工坊")
        || s.contains("灶")
        || s.contains("铁匠")
        || s.contains("焙茶")
    {
        "workshop"
    } else {
        "main_hall"
    }
}

/// Compute protected XZ cells near exterior doorways, gates, and staircases so furniture NEVER blocks `0.6x1.8` walkability!
pub(super) fn compute_protected_cells(
    world: &World,
    layer_fp: &HashSet<(i32, i32)>,
    fy: i32,
    stair_opt: Option<(i32, i32, i32)>,
) -> HashSet<(i32, i32)> {
    let mut protected: HashSet<(i32, i32)> = HashSet::new();
    for &(wx, wz) in layer_fp {
        for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let nx = wx + dx;
            let nz = wz + dz;
            if layer_fp.contains(&(nx, nz)) {
                continue;
            }
            let id1 = world.get_id(nx, fy + 1, nz);
            let id2 = world.get_id(nx, fy + 2, nz);
            let is_portal = |id: u16| {
                if id == 0 {
                    return false;
                }
                let bn = world.palette.vis(id).base_name.as_str();
                bn.ends_with("_door") || bn.ends_with("_fence_gate")
            };
            let is_open_doorway = is_portal(id1) || is_portal(id2) || (id1 == 0 && id2 == 0);
            if is_open_doorway {
                // Keep 2-block vestibule inward from the doorway completely clear of solid furniture!
                for step in 0..=2 {
                    let px = wx - dx * step;
                    let pz = wz - dz * step;
                    if layer_fp.contains(&(px, pz)) {
                        protected.insert((px, pz));
                    }
                    // Also keep 1-block lateral clearance directly inside the door threshold
                    if step <= 1 {
                        if layer_fp.contains(&(px + dz, pz + dx)) {
                            protected.insert((px + dz, pz + dx));
                        }
                        if layer_fp.contains(&(px - dz, pz - dx)) {
                            protected.insert((px - dz, pz - dx));
                        }
                    }
                }
            }
        }
    }
    if let Some((sx, sz, sr)) = stair_opt {
        for dx in -(sr + 1)..=(sr + 1) {
            for dz in -(sr + 1)..=(sr + 1) {
                protected.insert((sx + dx, sz + dz));
            }
        }
    }
    protected
}

pub(super) fn can_place_furniture(
    world: &World,
    x: i32,
    fy: i32,
    z: i32,
    layer_fp: &HashSet<(i32, i32)>,
    protected: &HashSet<(i32, i32)>,
) -> bool {
    layer_fp.contains(&(x, z))
        && !protected.contains(&(x, z))
        && world.get_id(x, fy, z) != 0
        && world.get_id(x, fy + 1, z) == 0
}

/// Place a lived-in semantic room layout on a single floor while guaranteeing open doorways,
/// protected staircases, warm lighting, and rich lived-in props.
pub(super) fn furnish_story_room(
    world: &mut World,
    layer_fp: &HashSet<(i32, i32)>,
    fy: i32,
    ceil_y: i32,
    room_type: &str,
    pal: &InteriorPalette,
    protected: &HashSet<(i32, i32)>,
) -> (usize, Vec<String>) {
    if layer_fp.len() < 12 || ceil_y <= fy + 2 {
        return (0, Vec::new());
    }
    let mut min_x = i32::MAX;
    let mut max_x = i32::MIN;
    let mut min_z = i32::MAX;
    let mut max_z = i32::MIN;
    for &(wx, wz) in layer_fp {
        min_x = min_x.min(wx);
        max_x = max_x.max(wx);
        min_z = min_z.min(wz);
        max_z = max_z.max(wz);
    }
    let cx = (min_x + max_x) / 2;
    let cz = (min_z + max_z) / 2;
    let span_x = max_x - min_x + 1;
    let span_z = max_z - min_z + 1;
    let headroom = ceil_y - fy - 1;

    let mut placed = 0usize;
    let mut features: Vec<String> = Vec::new();
    let mut occupied: HashSet<(i32, i32)> = HashSet::new();

    let try_set = |w: &mut World, x: i32, y: i32, z: i32, id: u16, placed: &mut usize| -> bool {
        if y >= w.min_y_limit && y <= w.max_y_limit && w.get_id(x, y, z) == 0 {
            w.set_id(x, y, z, id);
            *placed += 1;
            true
        } else {
            false
        }
    };

    match room_type {
        "main_hall" => {
            // 1. Rear ceremonial folding screen (屏风) + altar offering table (供案)
            let screen_half = ((span_x - 4) / 2).clamp(1, 3);
            let screen_z = min_z;
            let mut screen_ok = 0usize;
            for x in (cx - screen_half)..=(cx + screen_half) {
                if can_place_furniture(world, x, fy, screen_z, layer_fp, protected) {
                    let is_edge = x == cx - screen_half || x == cx + screen_half;
                    let b1 = if is_edge { pal.fence } else { pal.planks };
                    if try_set(world, x, fy + 1, screen_z, b1, &mut placed) {
                        occupied.insert((x, screen_z));
                        screen_ok += 1;
                        if headroom >= 3 {
                            try_set(
                                world,
                                x,
                                fy + 2,
                                screen_z,
                                if is_edge { pal.fence } else { pal.trap_s_open },
                                &mut placed,
                            );
                        }
                        if headroom >= 4 && !is_edge {
                            try_set(world, x, fy + 3, screen_z, pal.slab_bot, &mut placed);
                        }
                    }
                }
            }
            if screen_ok > 0 {
                features.push("lacquer_folding_screen".into());
            }

            // Altar offering table directly in front of screen (z = min_z + 1)
            let altar_z = min_z + 1;
            let altar_half = (screen_half - 1).clamp(1, 2);
            let mut altar_ok = 0usize;
            for x in (cx - altar_half)..=(cx + altar_half) {
                if !occupied.contains(&(x, altar_z))
                    && can_place_furniture(world, x, fy, altar_z, layer_fp, protected)
                {
                    let base = if x == cx - altar_half {
                        pal.stairs_top_e
                    } else if x == cx + altar_half {
                        pal.stairs_top_w
                    } else {
                        pal.slab_top
                    };
                    if try_set(world, x, fy + 1, altar_z, base, &mut placed) {
                        occupied.insert((x, altar_z));
                        altar_ok += 1;
                        let prop = if x == cx {
                            pal.decorated_pot
                        } else if (x - cx).abs() == 1 {
                            pal.candle_2
                        } else {
                            pal.potted_bamboo
                        };
                        try_set(world, x, fy + 2, altar_z, prop, &mut placed);
                    }
                }
            }
            if altar_ok > 0 {
                features.push("ceremonial_altar_table".into());
            }

            // 2. Symmetric side-wall armchairs (太师椅) + tea side tables (茶几)
            let mut seats_ok = 0usize;
            for &(sx, chair_st, arm_z_dir) in &[(min_x, pal.stairs_w, 1), (max_x, pal.stairs_e, 1)]
            {
                let mut z = min_z + 3;
                while z <= max_z - 2 {
                    let is_table = ((z - (min_z + 3)) % 3) == 1;
                    if !occupied.contains(&(sx, z))
                        && can_place_furniture(world, sx, fy, z, layer_fp, protected)
                    {
                        let b = if is_table { pal.fence } else { chair_st };
                        if try_set(world, sx, fy + 1, z, b, &mut placed) {
                            occupied.insert((sx, z));
                            seats_ok += 1;
                            if is_table {
                                try_set(
                                    world,
                                    sx,
                                    fy + 2,
                                    z,
                                    if (z + sx) % 2 == 0 {
                                        pal.flower_pot
                                    } else {
                                        pal.candle_1
                                    },
                                    &mut placed,
                                );
                            }
                        }
                    }
                    z += arm_z_dir;
                }
            }
            if seats_ok > 0 {
                features.push("symmetric_guest_armchairs".into());
            }

            // 3. Central brocade carpet runner (中轴织锦地毯 — walkable PassableAir!)
            let run_half = if span_x >= 9 { 1 } else { 0 };
            for z in (min_z + 3)..=(max_z - 1) {
                for x in (cx - run_half)..=(cx + run_half) {
                    if layer_fp.contains(&(x, z))
                        && !occupied.contains(&(x, z))
                        && world.get_id(x, fy, z) != 0
                        && world.get_id(x, fy + 1, z) == 0
                    {
                        let is_border = (x - cx).abs() == run_half && run_half > 0;
                        try_set(
                            world,
                            x,
                            fy + 1,
                            z,
                            if is_border {
                                pal.carpet_trim
                            } else {
                                pal.carpet_main
                            },
                            &mut placed,
                        );
                    }
                }
            }
            features.push("brocade_carpet_runner".into());
        }

        "teahouse" => {
            // 1. Rear Tea Counter Bar (煮茶柜台) + Rear Shelf Wall (茶罐博古架)
            let shelf_z = min_z;
            let bar_z = (min_z + 2).min(cz);
            let bar_x0 = min_x + 1;
            let bar_x1 = (cx + 1).min(max_x - 2);
            let mut bar_ok = 0usize;
            for x in bar_x0..=bar_x1 {
                if can_place_furniture(world, x, fy, shelf_z, layer_fp, protected) {
                    let sh = if x % 2 == 0 {
                        pal.chiseled_shelf
                    } else {
                        pal.barrel
                    };
                    if try_set(world, x, fy + 1, shelf_z, sh, &mut placed) {
                        occupied.insert((x, shelf_z));
                        if headroom >= 3 {
                            try_set(
                                world,
                                x,
                                fy + 2,
                                shelf_z,
                                if x % 2 == 0 {
                                    pal.decorated_pot
                                } else {
                                    pal.potted_bamboo
                                },
                                &mut placed,
                            );
                        }
                    }
                }
                if span_z >= 7
                    && can_place_furniture(world, x, fy, bar_z, layer_fp, protected)
                    && try_set(world, x, fy + 1, bar_z, pal.stairs_top_n, &mut placed)
                {
                    occupied.insert((x, bar_z));
                    bar_ok += 1;
                    if (x - bar_x0) % 2 == 0 {
                        try_set(
                            world,
                            x,
                            fy + 2,
                            bar_z,
                            if x == bar_x0 {
                                pal.decorated_pot
                            } else {
                                pal.candle_1
                            },
                            &mut placed,
                        );
                    }
                }
            }
            if bar_ok > 0 {
                features.push("tea_service_counter_and_shelf".into());
            }

            // 2. Corner Brick Tea Stove / Kettle Hearth (青砖茶灶)
            let stove_x = max_x;
            let stove_z = min_z;
            if can_place_furniture(world, stove_x, fy, stove_z, layer_fp, protected) {
                try_set(
                    world,
                    stove_x,
                    fy + 1,
                    stove_z,
                    pal.smoker_lit_s,
                    &mut placed,
                );
                occupied.insert((stove_x, stove_z));
                if headroom >= 3 {
                    try_set(
                        world,
                        stove_x,
                        fy + 2,
                        stove_z,
                        pal.brick_stairs_top_s,
                        &mut placed,
                    );
                }
                if can_place_furniture(world, stove_x - 1, fy, stove_z, layer_fp, protected) {
                    try_set(world, stove_x - 1, fy + 1, stove_z, pal.barrel, &mut placed);
                    try_set(
                        world,
                        stove_x - 1,
                        fy + 2,
                        stove_z,
                        pal.flower_pot,
                        &mut placed,
                    );
                    occupied.insert((stove_x - 1, stove_z));
                }
                features.push("brick_tea_hearth".into());
            }

            // 3. Cozy Window Tea Booths + Lattice Dividers (临窗雅座与木格屏风)
            let mut booths = 0usize;
            let candidate_centers = [
                (min_x + 2, max_z - 1),
                (max_x - 2, max_z - 1),
                (min_x + 2, cz),
                (max_x - 2, cz),
            ];
            for (bx, bz) in candidate_centers {
                if booths >= 4 {
                    break;
                }
                if !occupied.contains(&(bx, bz))
                    && can_place_furniture(world, bx, fy, bz, layer_fp, protected)
                    && can_place_furniture(world, bx - 1, fy, bz, layer_fp, protected)
                    && can_place_furniture(world, bx + 1, fy, bz, layer_fp, protected)
                {
                    // Center table + 2 facing tea stools
                    try_set(world, bx, fy + 1, bz, pal.fence, &mut placed);
                    try_set(world, bx, fy + 2, bz, pal.plate, &mut placed);
                    try_set(world, bx - 1, fy + 1, bz, pal.stairs_w, &mut placed);
                    try_set(world, bx + 1, fy + 1, bz, pal.stairs_e, &mut placed);
                    occupied.insert((bx, bz));
                    occupied.insert((bx - 1, bz));
                    occupied.insert((bx + 1, bz));
                    // Optional lattice partition screen behind booth if space permits
                    if bz - 2 > bar_z
                        && can_place_furniture(world, bx, fy, bz - 2, layer_fp, protected)
                        && !occupied.contains(&(bx, bz - 2))
                    {
                        try_set(world, bx, fy + 1, bz - 2, pal.trap_s_open, &mut placed);
                        if headroom >= 3 {
                            try_set(world, bx, fy + 2, bz - 2, pal.trap_s_open, &mut placed);
                        }
                        occupied.insert((bx, bz - 2));
                    }
                    booths += 1;
                }
            }
            if booths > 0 {
                features.push(format!("tea_booths_x{}", booths));
            }
        }

        "library" => {
            // 1. Floor-to-ceiling Bookshelf Alcoves along rear, west, and east walls
            let mut shelf_cols = 0usize;
            for &(wx, wz) in layer_fp {
                let on_wall = wz == min_z || wx == min_x || wx == max_x;
                if !on_wall || protected.contains(&(wx, wz)) || occupied.contains(&(wx, wz)) {
                    continue;
                }
                // Skip wall positions adjacent to exterior glass windows so natural light enters!
                let adj_glass = [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|&(dx, dz)| {
                    if layer_fp.contains(&(wx + dx, wz + dz)) {
                        return false;
                    }
                    let bn = world
                        .palette
                        .vis(world.get_id(wx + dx, fy + 2, wz + dz))
                        .base_name
                        .as_str();
                    bn.contains("glass") || bn.contains("pane")
                });
                if adj_glass {
                    continue;
                }
                if can_place_furniture(world, wx, fy, wz, layer_fp, protected) {
                    let top_h = (headroom - 1).clamp(1, 3);
                    for dy in 1..=top_h {
                        let blk = if (wx + wz + dy) % 3 == 0 {
                            pal.chiseled_shelf
                        } else {
                            pal.bookshelf
                        };
                        try_set(world, wx, fy + dy, wz, blk, &mut placed);
                    }
                    if headroom >= top_h + 2 {
                        try_set(world, wx, fy + top_h + 1, wz, pal.trap_top, &mut placed);
                    }
                    occupied.insert((wx, wz));
                    shelf_cols += 1;
                }
            }
            if shelf_cols > 0 {
                features.push("bookshelf_alcoves".into());
            }

            // 2. Central Scholar Desk + Lectern + Carpet Mat (文人长书案与讲坛)
            let mut desk_ok = 0usize;
            for dx in -1..=1 {
                let x = cx + dx;
                if can_place_furniture(world, x, fy, cz, layer_fp, protected)
                    && !occupied.contains(&(x, cz))
                {
                    let b = if dx == 0 {
                        pal.slab_top
                    } else if dx < 0 {
                        pal.stairs_top_e
                    } else {
                        pal.stairs_top_w
                    };
                    if try_set(world, x, fy + 1, cz, b, &mut placed) {
                        occupied.insert((x, cz));
                        desk_ok += 1;
                        let prop = if dx == 0 {
                            pal.candle_2
                        } else if dx < 0 {
                            pal.potted_bamboo
                        } else {
                            pal.flower_pot
                        };
                        try_set(world, x, fy + 2, cz, prop, &mut placed);
                    }
                }
            }
            if can_place_furniture(world, cx, fy, cz - 1, layer_fp, protected)
                && !occupied.contains(&(cx, cz - 1))
            {
                try_set(world, cx, fy + 1, cz - 1, pal.stairs_n, &mut placed);
                occupied.insert((cx, cz - 1));
            }
            if can_place_furniture(world, cx + 2, fy, cz, layer_fp, protected)
                && !occupied.contains(&(cx + 2, cz))
            {
                try_set(world, cx + 2, fy + 1, cz, pal.lectern_s, &mut placed);
                occupied.insert((cx + 2, cz));
            }
            if can_place_furniture(world, cx - 2, fy, cz, layer_fp, protected)
                && !occupied.contains(&(cx - 2, cz))
            {
                try_set(world, cx - 2, fy + 1, cz, pal.cartography, &mut placed);
                occupied.insert((cx - 2, cz));
            }
            if desk_ok > 0 {
                features.push("scholar_desk_and_lectern".into());
            }
        }

        "bedroom" => {
            // 1. Paired Canopied Bed Alcove (拔步帷幔床榻 — guaranteed paired head + foot!)
            let bx = cx;
            let bz_head = min_z;
            let bz_foot = min_z + 1;
            if can_place_furniture(world, bx, fy, bz_head, layer_fp, protected)
                && can_place_furniture(world, bx, fy, bz_foot, layer_fp, protected)
            {
                try_set(world, bx, fy + 1, bz_head, pal.bed_head_n, &mut placed);
                try_set(world, bx, fy + 1, bz_foot, pal.bed_foot_n, &mut placed);
                occupied.insert((bx, bz_head));
                occupied.insert((bx, bz_foot));
                // Double bed if adjacent column is free!
                if can_place_furniture(world, bx + 1, fy, bz_head, layer_fp, protected)
                    && can_place_furniture(world, bx + 1, fy, bz_foot, layer_fp, protected)
                {
                    try_set(world, bx + 1, fy + 1, bz_head, pal.bed_head_n, &mut placed);
                    try_set(world, bx + 1, fy + 1, bz_foot, pal.bed_foot_n, &mut placed);
                    occupied.insert((bx + 1, bz_head));
                    occupied.insert((bx + 1, bz_foot));
                }
                // Canopy posts + warm bedside nightstand
                if can_place_furniture(world, bx - 1, fy, bz_head, layer_fp, protected) {
                    try_set(world, bx - 1, fy + 1, bz_head, pal.barrel, &mut placed);
                    try_set(world, bx - 1, fy + 2, bz_head, pal.candle_2, &mut placed);
                    occupied.insert((bx - 1, bz_head));
                }
                if headroom >= 4 {
                    for px in [bx - 1, bx + 2] {
                        if layer_fp.contains(&(px, bz_foot))
                            && !protected.contains(&(px, bz_foot))
                            && world.get_id(px, fy + 1, bz_foot) == 0
                        {
                            try_set(world, px, fy + 1, bz_foot, pal.fence, &mut placed);
                            try_set(world, px, fy + 2, bz_foot, pal.fence, &mut placed);
                            try_set(world, px, fy + 3, bz_foot, pal.slab_top, &mut placed);
                            occupied.insert((px, bz_foot));
                        }
                    }
                    for cx_b in bx..=(bx + 1) {
                        if layer_fp.contains(&(cx_b, bz_head)) {
                            try_set(world, cx_b, fy + 3, bz_head, pal.trap_top, &mut placed);
                            try_set(world, cx_b, fy + 3, bz_foot, pal.trap_top, &mut placed);
                        }
                    }
                }
                features.push("canopied_bed_alcove".into());
            }

            // 2. Wardrobe + Vanity Desk along opposite side wall
            let wx = min_x;
            for z in (cz - 1)..=(cz + 1) {
                if !occupied.contains(&(wx, z))
                    && can_place_furniture(world, wx, fy, z, layer_fp, protected)
                {
                    let b = if z == cz { pal.chest } else { pal.barrel };
                    try_set(world, wx, fy + 1, z, b, &mut placed);
                    if headroom >= 3 {
                        try_set(
                            world,
                            wx,
                            fy + 2,
                            z,
                            if z == cz {
                                pal.potted_azalea
                            } else {
                                pal.barrel
                            },
                            &mut placed,
                        );
                    }
                    occupied.insert((wx, z));
                }
            }
            features.push("wardrobe_and_nightstand".into());

            // 3. Privacy Lattice Screen (木格折屏) separating doorway & bed
            let scr_z = (bz_foot + 2).min(max_z - 1);
            for dx in -1..=1 {
                let sx = cx + dx;
                if !occupied.contains(&(sx, scr_z))
                    && can_place_furniture(world, sx, fy, scr_z, layer_fp, protected)
                {
                    try_set(world, sx, fy + 1, scr_z, pal.trap_s_open, &mut placed);
                    if headroom >= 3 {
                        try_set(world, sx, fy + 2, scr_z, pal.trap_s_open, &mut placed);
                    }
                    occupied.insert((sx, scr_z));
                }
            }
            features.push("privacy_lattice_screen".into());
        }

        "tavern" => {
            // 1. Long Tavern Bar + Barrel Keg Wall (酒柜与酒桶墙)
            for x in (min_x + 1)..=(max_x - 2) {
                if can_place_furniture(world, x, fy, min_z, layer_fp, protected) {
                    try_set(world, x, fy + 1, min_z, pal.barrel, &mut placed);
                    if headroom >= 3 {
                        try_set(
                            world,
                            x,
                            fy + 2,
                            min_z,
                            if x % 2 == 0 {
                                pal.barrel
                            } else {
                                pal.brewing_stand
                            },
                            &mut placed,
                        );
                    }
                    occupied.insert((x, min_z));
                }
                if span_z >= 7 && can_place_furniture(world, x, fy, min_z + 2, layer_fp, protected)
                {
                    try_set(world, x, fy + 1, min_z + 2, pal.stairs_top_n, &mut placed);
                    if x % 3 == 0 {
                        try_set(world, x, fy + 2, min_z + 2, pal.candle_2, &mut placed);
                    }
                    occupied.insert((x, min_z + 2));
                }
            }
            features.push("tavern_bar_and_keg_wall".into());

            // 2. Banquet Tables + Fireplace
            if can_place_furniture(world, max_x, fy, cz, layer_fp, protected) {
                try_set(world, max_x, fy + 1, cz, pal.campfire_lit, &mut placed);
                if headroom >= 3 {
                    try_set(world, max_x, fy + 2, cz, pal.iron_bars, &mut placed);
                }
                occupied.insert((max_x, cz));
                features.push("hearth_fireplace".into());
            }
            for x in (min_x + 2)..=(max_x - 3) {
                if !occupied.contains(&(x, cz + 1))
                    && can_place_furniture(world, x, fy, cz + 1, layer_fp, protected)
                {
                    try_set(world, x, fy + 1, cz + 1, pal.slab_top, &mut placed);
                    if x % 2 == 0 {
                        try_set(world, x, fy + 2, cz + 1, pal.candle_1, &mut placed);
                    }
                    occupied.insert((x, cz + 1));
                }
                if !occupied.contains(&(x, cz + 2))
                    && can_place_furniture(world, x, fy, cz + 2, layer_fp, protected)
                {
                    try_set(world, x, fy + 1, cz + 2, pal.stairs_n, &mut placed);
                    occupied.insert((x, cz + 2));
                }
            }
            features.push("banquet_tables".into());
        }

        "workshop" => {
            // 1. Masonry Furnace / Smoker / Cauldron Hearth Line
            let stations = [
                pal.furnace_lit_s,
                pal.smoker_lit_s,
                pal.cauldron_water,
                pal.crafting_table,
                pal.anvil,
            ];
            for (idx, &st_blk) in stations.iter().enumerate() {
                let x = min_x + 1 + idx as i32;
                if x < max_x && can_place_furniture(world, x, fy, min_z, layer_fp, protected) {
                    try_set(world, x, fy + 1, min_z, st_blk, &mut placed);
                    if idx < 2 && headroom >= 3 {
                        try_set(world, x, fy + 2, min_z, pal.brick_stairs_top_s, &mut placed);
                    }
                    occupied.insert((x, min_z));
                }
            }
            features.push("masonry_hearth_and_workstations".into());

            // 2. Supply Racks along side wall
            for z in (min_z + 2)..=(max_z - 1) {
                if !occupied.contains(&(max_x, z))
                    && can_place_furniture(world, max_x, fy, z, layer_fp, protected)
                {
                    let blk = if z % 3 == 0 {
                        pal.chest
                    } else if z % 3 == 1 {
                        pal.barrel
                    } else {
                        pal.decorated_pot
                    };
                    try_set(world, max_x, fy + 1, z, blk, &mut placed);
                    if headroom >= 3 && z % 2 == 0 {
                        try_set(world, max_x, fy + 2, z, pal.barrel, &mut placed);
                    }
                    occupied.insert((max_x, z));
                }
            }
            features.push("storage_supply_racks".into());
        }

        _ => {}
    }

    // Universal Lived-In Polish for EVERY furnished room:
    // A) Potted indoor greenery in 1..2 safe free corners (decorated_pot + persistent flowering_azalea_leaves!)
    let mut planters = 0usize;
    for &(px, pz) in &[
        (min_x, max_z),
        (max_x, max_z),
        (min_x, min_z),
        (max_x, min_z),
    ] {
        if planters >= 2 {
            break;
        }
        if !occupied.contains(&(px, pz))
            && can_place_furniture(world, px, fy, pz, layer_fp, protected)
        {
            try_set(world, px, fy + 1, pz, pal.decorated_pot, &mut placed);
            if headroom >= 3 {
                try_set(world, px, fy + 2, pz, pal.azalea_leaves, &mut placed);
            }
            occupied.insert((px, pz));
            planters += 1;
        }
    }
    if planters > 0 {
        features.push("potted_indoor_greenery".into());
    }

    // B) Zoned woven floor rug on open walkable center (if not already carpeted by main_hall)
    if room_type != "main_hall" && span_x >= 5 && span_z >= 5 {
        let rx0 = (cx - 1).max(min_x + 1);
        let rx1 = (cx + 1).min(max_x - 1);
        let rz0 = (cz - 1).max(min_z + 1);
        let rz1 = (cz + 1).min(max_z - 1);
        let mut rug_cnt = 0usize;
        for x in rx0..=rx1 {
            for z in rz0..=rz1 {
                if layer_fp.contains(&(x, z))
                    && !occupied.contains(&(x, z))
                    && world.get_id(x, fy, z) != 0
                    && world.get_id(x, fy + 1, z) == 0
                {
                    let edge = x == rx0 || x == rx1 || z == rz0 || z == rz1;
                    if try_set(
                        world,
                        x,
                        fy + 1,
                        z,
                        if edge {
                            pal.carpet_trim
                        } else {
                            pal.carpet_main
                        },
                        &mut placed,
                    ) {
                        rug_cnt += 1;
                    }
                }
            }
        }
        if rug_cnt > 0 {
            features.push("woven_area_rug".into());
        }
    }

    // C) Guaranteed Warm Interior Lighting (scans up to actual solid ceiling so pitched/vaulted/high roofs get real hanging lanterns!)
    let light_step = 4;
    let mut lights = 0usize;
    let mut lx = min_x + 2;
    while lx < max_x {
        let mut lz = min_z + 2;
        while lz < max_z {
            if layer_fp.contains(&(lx, lz)) {
                // Find actual solid ceiling above (lx, lz) within [fy + 4 ..= ceil_y + 6]
                let mut found_ceil: Option<i32> = None;
                let max_scan = (ceil_y + 6).min(world.max_y_limit);
                for sy in (fy + 4)..=max_scan {
                    if world.get_id(lx, sy, lz) != 0 {
                        found_ceil = Some(sy);
                        break;
                    }
                }
                if let Some(sy) = found_ceil {
                    let ly = sy - 1;
                    if ly >= fy + 3 && world.get_id(lx, ly, lz) == 0 {
                        let gap = sy - fy - 1;
                        if gap >= 5 && ly > fy + 3 && world.get_id(lx, ly - 1, lz) == 0 {
                            try_set(world, lx, ly, lz, pal.chain_y, &mut placed);
                            try_set(world, lx, ly - 1, lz, pal.lantern_hang, &mut placed);
                        } else {
                            try_set(world, lx, ly, lz, pal.lantern_hang, &mut placed);
                        }
                        lights += 1;
                    }
                }
            }
            lz += light_step;
        }
        lx += light_step;
    }
    if lights == 0 {
        // Fallback standing lantern on a safe corner floor cell if ceiling is vaulted/high
        for &(lx2, lz2) in &[(cx, cz), (min_x + 1, min_z + 1), (max_x - 1, max_z - 1)] {
            if !occupied.contains(&(lx2, lz2))
                && can_place_furniture(world, lx2, fy, lz2, layer_fp, protected)
            {
                try_set(world, lx2, fy + 1, lz2, pal.lantern_stand, &mut placed);
                lights += 1;
                break;
            }
        }
    }
    if lights > 0 {
        features.push(format!("warm_lighting_x{}", lights));
    }

    // D) Decorative Wall Tapestry Banners on solid rear wall at eye/upper height
    if headroom >= 3 {
        for x in [cx - 2, cx + 2] {
            if layer_fp.contains(&(x, min_z))
                && !protected.contains(&(x, min_z))
                && world.get_id(x, fy + 2, min_z - 1) != 0
                && world.get_id(x, fy + 2, min_z) == 0
            {
                try_set(world, x, fy + 2, min_z, pal.banner_s, &mut placed);
            }
        }
    }

    (placed, features)
}

pub fn build_interior_structure_with_report(world: &mut World, args: &Value) -> Value {
    let [x0, y0, z0, x1, y1, z1] = parse_bounds_from_args(args);
    let floor_h = j_i32(args, "floor_height", 5).clamp(4, 12);
    let bay_size = j_i32(args, "bay_size", 5).clamp(3, 12);
    let add_floors = j_bool(args, "floors", true);
    let add_columns = j_bool(args, "columns", true);
    let add_stairs = j_bool(args, "stairs", true);
    let add_trusses = j_bool(args, "trusses", true);
    let stair_type = j_str(args, "stair_type", "spiral").to_lowercase();
    let want_furnish = j_bool(args, "furnish", false)
        || args.get("room_type").and_then(|v| v.as_str()).is_some()
        || args.get("story_rooms").and_then(|v| v.as_array()).is_some();
    let default_room_type = j_str(args, "room_type", "auto").to_string();
    let story_rooms_arr: Vec<String> = args
        .get("story_rooms")
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(|s| s.to_string()))
                .collect()
        })
        .unwrap_or_default();

    let b_floor = world
        .palette
        .get_or_insert(j_str(args, "floor", "spruce_planks"));
    let b_beam = world
        .palette
        .get_or_insert(j_str(args, "beam", "stripped_spruce_log"));
    let b_col = world
        .palette
        .get_or_insert(j_str(args, "column", "stone_brick_wall"));
    let b_col_base =
        world
            .palette
            .get_or_insert(j_str(args, "column_base", "chiseled_stone_bricks"));
    let b_light = world
        .palette
        .get_or_insert(j_str(args, "light", "lantern[hanging=true]"));

    // Detect true enclosed interior XZ footprint at ground story!
    let footprint =
        detect_interior_footprint(world, x0, z0, x1, z1, y0 + 1, (y0 + floor_h - 1).min(y1));
    if footprint.is_empty() {
        return json!({
            "kind": "interior_structure",
            "stories_built": 0,
            "note": "No enclosed interior footprint detected inside given bounds."
        });
    }

    let mut min_ix = i32::MAX;
    let mut max_ix = i32::MIN;
    let mut min_iz = i32::MAX;
    let mut max_iz = i32::MIN;
    for &(wx, wz) in &footprint {
        min_ix = min_ix.min(wx);
        max_ix = max_ix.max(wx);
        min_iz = min_iz.min(wz);
        max_iz = max_iz.max(wz);
    }

    // Detect lowest roof underside over interior to know where upper stories stop & attic trusses begin!
    let mut attic_y = y1;
    let mut ceiling_samples = Vec::new();
    for &(wx, wz) in &footprint {
        let mut hit_roof = false;
        for wy in (y0 + 3..=y1).rev() {
            let id = world.get_id(wx, wy, wz);
            if id != 0 && !world.palette.vis(id).is_water {
                hit_roof = true;
            } else if hit_roof {
                ceiling_samples.push(wy);
                break;
            }
        }
    }
    if !ceiling_samples.is_empty() {
        ceiling_samples.sort_unstable();
        // Use 25th percentile ceiling height so pitched eaves naturally define the attic line!
        attic_y = ceiling_samples[ceiling_samples.len() / 4].max(y0 + floor_h);
    }

    // Compute story elevations strictly below attic line (each story gets `floor_h - 1 >= 3` blocks headroom!)
    let mut story_ys: Vec<i32> = vec![y0];
    let mut next_y = y0 + floor_h;
    while next_y + 3 <= attic_y {
        story_ys.push(next_y);
        next_y += floor_h;
    }

    // Choose optimal staircase anchor tucked off-center (leaving central nave/hall sightline open!)
    let span_x = max_ix - min_ix + 1;
    let span_z = max_iz - min_iz + 1;
    let stair_r = if span_x.min(span_z) >= 9 { 3 } else { 2 };
    let stair_cx = j_i32(
        args,
        "stair_cx",
        (min_ix + stair_r + 1).min((min_ix + max_ix) / 2),
    );
    let stair_cz = j_i32(
        args,
        "stair_cz",
        (min_iz + stair_r + 1).min((min_iz + max_iz) / 2),
    );

    // 1) Place interior floor slabs (skipping existing walls automatically because `footprint` is strictly interior!)
    if add_floors {
        for (si, &fy) in story_ys.iter().enumerate() {
            if fy < world.min_y_limit || fy > world.max_y_limit {
                continue;
            }
            let layer_fp = if si == 0 {
                footprint.clone()
            } else {
                let fp_s = detect_interior_footprint(
                    world,
                    x0,
                    z0,
                    x1,
                    z1,
                    fy + 1,
                    (fy + floor_h - 1).min(y1),
                );
                if fp_s.len() >= 9 {
                    fp_s
                } else {
                    footprint.clone()
                }
            };
            for &(wx, wz) in &layer_fp {
                let is_perimeter_beam = !layer_fp.contains(&(wx + 1, wz))
                    || !layer_fp.contains(&(wx - 1, wz))
                    || !layer_fp.contains(&(wx, wz + 1))
                    || !layer_fp.contains(&(wx, wz - 1));
                if si == 0 {
                    // Ground floor: only fill where empty or dirt/grass so existing crafted floors stay safe
                    let cur = world.get_id(wx, fy, wz);
                    if cur == 0
                        || matches!(
                            world.palette.vis(cur).base_name.as_str(),
                            "grass_block" | "dirt"
                        )
                    {
                        world.set_id(wx, fy, wz, if is_perimeter_beam { b_beam } else { b_floor });
                    }
                } else {
                    world.set_id(wx, fy, wz, if is_perimeter_beam { b_beam } else { b_floor });
                }
            }
        }
    }

    // 2) Place rhythmic structural column grid with bases, shafts, capitals & warm bay lanterns!
    if add_columns && span_x >= 6 && span_z >= 6 {
        let mut xs = Vec::new();
        let mut zs = Vec::new();
        // Symmetric bay placement inset by 2..3 blocks from interior walls
        let x_inset = 2.min(span_x / 4);
        let z_inset = 2.min(span_z / 4);
        let mut x = min_ix + x_inset;
        while x <= max_ix - x_inset {
            xs.push(x);
            x += bay_size;
        }
        let mut z = min_iz + z_inset;
        while z <= max_iz - z_inset {
            zs.push(z);
            z += bay_size;
        }
        let top_col_y = *story_ys.last().unwrap_or(&y0) + floor_h - 1;
        for &cx_c in &xs {
            for &cz_c in &zs {
                if !footprint.contains(&(cx_c, cz_c)) {
                    continue;
                }
                // Don't block staircase footprint!
                if add_stairs && story_ys.len() > 1 {
                    let dist_st = ((cx_c - stair_cx).abs()).max((cz_c - stair_cz).abs());
                    if dist_st <= stair_r + 1 {
                        continue;
                    }
                }
                for (si, &fy) in story_ys.iter().enumerate() {
                    let ceil_y = if si + 1 < story_ys.len() {
                        story_ys[si + 1]
                    } else {
                        attic_y.min(top_col_y)
                    };
                    if ceil_y <= fy + 2 {
                        continue;
                    }
                    for wy in (fy + 1)..ceil_y {
                        if wy < world.min_y_limit || wy > world.max_y_limit {
                            continue;
                        }
                        let blk = if wy == fy + 1 || wy == ceil_y - 1 {
                            b_col_base
                        } else {
                            b_col
                        };
                        world.set_id(cx_c, wy, cz_c, blk);
                    }
                }
            }
        }
        // Hang warm lanterns at midpoints between column bays under upper floor ceilings!
        for pair_x in xs.windows(2) {
            for pair_z in zs.windows(2) {
                let lx = (pair_x[0] + pair_x[1]) / 2;
                let lz = (pair_z[0] + pair_z[1]) / 2;
                if !footprint.contains(&(lx, lz)) {
                    continue;
                }
                for &fy in story_ys.iter().skip(1) {
                    if world.get_id(lx, fy - 1, lz) == 0 && world.get_id(lx, fy, lz) != 0 {
                        world.set_id(lx, fy - 1, lz, b_light);
                    }
                }
            }
        }
    }

    // 3) Connect multi-story floors with a headroom-verified Staircase!
    if add_stairs
        && story_ys.len() >= 2
        && let Some(&top_floor_y) = story_ys.last()
    {
        let st_args = json!({
            "cx": stair_cx,
            "cz": stair_cz,
            "y_start": y0,
            "y_end": top_floor_y,
            "stair_type": stair_type,
            "radius": stair_r,
            "width": j_i32(args, "stair_width", 2),
            "headroom": 3,
            "step_block": j_str(args, "floor", "spruce_planks"),
            "pillar": j_str(args, "beam", "stripped_spruce_log"),
            "railing": j_str(args, "railing", "spruce_fence"),
            "facing": j_str(args, "stair_facing", "north"),
            "force_carve": true
        });
        build_interior_staircase(world, &st_args);
    }

    // 4) Fit exposed roof trusses cleanly beneath the top roof shell!
    if add_trusses && y1 > attic_y + 1 {
        let tr_args = json!({
            "bounds": [x0, attic_y.saturating_sub(2).max(y0), z0, x1, y1, z1],
            "tie_y": attic_y,
            "truss_spacing": j_i32(args, "truss_spacing", 4),
            "truss_style": j_str(args, "truss_style", "king_post"),
            "beam": j_str(args, "beam", "stripped_spruce_log"),
            "rafter": j_str(args, "floor", "spruce_planks"),
            "strut": j_str(args, "railing", "spruce_fence")
        });
        build_roof_truss(world, &tr_args);
    }

    // 5) Semantic Room Furnishing & Lived-In Interior Details (v1.1.3)
    // Guaranteed doorway + staircase clearance so 0.6x1.8 player walkability stays 100% open!
    let mut story_reports: Vec<Value> = Vec::new();
    let mut total_furnish_blocks = 0usize;
    if want_furnish {
        let stair_guard = if add_stairs && story_ys.len() >= 2 {
            Some((stair_cx, stair_cz, stair_r))
        } else {
            None
        };
        let top_col_y = *story_ys.last().unwrap_or(&y0) + floor_h - 1;
        for (si, &fy) in story_ys.iter().enumerate() {
            let layer_fp = if si == 0 {
                footprint.clone()
            } else {
                let fp_s = detect_interior_footprint(
                    world,
                    x0,
                    z0,
                    x1,
                    z1,
                    fy + 1,
                    (fy + floor_h - 1).min(y1),
                );
                if fp_s.len() >= 9 {
                    fp_s
                } else {
                    footprint.clone()
                }
            };
            let ceil_y = if si + 1 < story_ys.len() {
                story_ys[si + 1]
            } else {
                attic_y.min(top_col_y)
            };
            let raw_rt = story_rooms_arr
                .get(si)
                .map(|s| s.as_str())
                .unwrap_or(default_room_type.as_str());
            let rtype = normalize_room_type(raw_rt, si, span_x.min(span_z));
            let pal = build_interior_palette(world, args, rtype);
            let protected = compute_protected_cells(world, &layer_fp, fy, stair_guard);
            let (placed, feats) =
                furnish_story_room(world, &layer_fp, fy, ceil_y, rtype, &pal, &protected);
            total_furnish_blocks += placed;
            story_reports.push(json!({
                "story_index": si + 1,
                "floor_y": fy,
                "ceiling_y": ceil_y,
                "room_type": rtype,
                "furniture_blocks_placed": placed,
                "protected_clearance_cells": protected.len(),
                "features": feats
            }));
        }
    }

    json!({
        "kind": "interior_structure",
        "stories_built": story_ys.len(),
        "story_ys": story_ys,
        "attic_y": attic_y,
        "footprint_cells": footprint.len(),
        "furnished": want_furnish,
        "total_furnish_blocks": total_furnish_blocks,
        "story_furnishing": story_reports
    })
}
