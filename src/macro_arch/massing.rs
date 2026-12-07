use super::facade::build_cga_facade;
use super::roof::build_multi_wing_roof;
use super::site::build_site_grounding;
use super::{
    ArchPalette, Rng64, j_bool, j_f32, j_i32, j_str, put, slab_for, stair_for, terrain_ground_y,
    wall_for,
};
use crate::world::World;
use serde_json::{Value, json};
use std::collections::HashSet;

// ============================================================================
// Pillar 2C: Greybox -> Meso -> Detailed Multi-Wing Macro Massing Compiler
// ============================================================================

#[derive(Clone)]
struct MassWing {
    id: String,
    x0: i32,
    z0: i32,
    x1: i32,
    z1: i32,
    base_y: i32,
    floors: i32,
    floor_h: i32,
    height: i32,
    role: String, // "main" | "wing" | "tower" | "bridge" | "courtyard_void"
    relief_depth: i32,
    arch_style: String,
    bay_rhythm: String,
    roof_profile: String,
    roof_pitch_deg: f32,
    eave_depth: i32,
    ridge_axis: String,
    corner_lift: f32,
    yaw: f32,
}

impl MassWing {
    fn from_value(v: &Value, idx: usize, def_base_y: i32, def_style: &str) -> Self {
        let (x0, z0, x1, z1) = if let (Some(a0), Some(b0), Some(a1), Some(b1)) = (
            v.get("x0").and_then(|x| x.as_i64()),
            v.get("z0").and_then(|x| x.as_i64()),
            v.get("x1").and_then(|x| x.as_i64()),
            v.get("z1").and_then(|x| x.as_i64()),
        ) {
            (
                a0.min(a1) as i32,
                b0.min(b1) as i32,
                a0.max(a1) as i32,
                b0.max(b1) as i32,
            )
        } else {
            let cx = j_i32(v, "cx", 0);
            let cz = j_i32(v, "cz", 0);
            let w = j_i32(v, "w", j_i32(v, "width", 26)).max(6);
            let d = j_i32(v, "d", j_i32(v, "depth", 20)).max(6);
            (
                cx - w / 2,
                cz - d / 2,
                cx - w / 2 + w - 1,
                cz - d / 2 + d - 1,
            )
        };
        let role = j_str(v, "role", if idx == 0 { "main" } else { "wing" }).to_lowercase();
        let floors = j_i32(
            v,
            "floors",
            if role == "tower" {
                6
            } else if role == "main" {
                3
            } else {
                2
            },
        )
        .clamp(1, 16);
        let floor_h = j_i32(v, "floor_h", if role == "main" { 7 } else { 6 }).clamp(4, 14);
        let height = j_i32(v, "height", floors * floor_h + 5).clamp(8, 160);
        let w = x1 - x0 + 1;
        let d = z1 - z0 + 1;
        let def_relief = if w.max(d) >= 40 {
            5
        } else if w.max(d) >= 22 {
            4
        } else {
            3
        };
        let def_profile = match def_style {
            "chinese" | "tang_song" | "japanese" => "concave_eave",
            "steampunk" | "victorian" => "mansard",
            "desert" | "fantasy" => "ogee",
            "modern" => "convex_dome",
            _ => "straight",
        };
        let def_arch = match def_style {
            "gothic" | "fantasy" => "pointed_gothic",
            "desert" | "desert_byzantine" => "horseshoe",
            "chinese" | "tang_song" => "chinese_dougong",
            "modern" | "cyberpunk" => "curved_modern",
            _ => "semicircular",
        };
        Self {
            id: j_str(v, "id", &format!("wing_{}", idx)).to_string(),
            x0,
            z0,
            x1,
            z1,
            base_y: j_i32(v, "base_y", j_i32(v, "y", def_base_y)),
            floors,
            floor_h,
            height,
            role,
            relief_depth: j_i32(v, "relief_depth", def_relief).clamp(2, 8),
            arch_style: j_str(v, "arch_style", def_arch).to_lowercase(),
            bay_rhythm: j_str(v, "bay_rhythm", "abcba").to_lowercase(),
            roof_profile: j_str(v, "roof_profile", def_profile).to_lowercase(),
            roof_pitch_deg: j_f32(v, "roof_pitch_deg", 38.0).clamp(12.0, 68.0),
            eave_depth: j_i32(
                v,
                "eave_depth",
                if def_style == "chinese" || def_style == "japanese" {
                    4
                } else {
                    2
                },
            )
            .clamp(0, 6),
            ridge_axis: j_str(v, "ridge_axis", "auto").to_lowercase(),
            corner_lift: j_f32(
                v,
                "corner_lift",
                if def_profile == "concave_eave" {
                    2.5
                } else {
                    0.0
                },
            ),
            yaw: j_f32(v, "yaw", 0.0),
        }
    }
}

/// Rotate all non-air blocks built in `scratch` watertightly around `(cx, base_y, cz)` by `yaw_deg`
/// into `target` using 5-point XZ supersampling + nearest-90° blockstate orientation transform + terrain grounding.
fn stamp_rotated_wing(
    scratch: &World,
    target: &mut World,
    pivot: (f32, i32, f32),
    yaw_deg: f32,
    ground_block: &str,
    auto_ground: bool,
) -> usize {
    let (cx, base_y, cz) = pivot;
    let Some(b) = scratch.info().bounds else {
        return 0;
    };
    let (bx0, by0, bz0, bx1, by1, bz1) = (b.min_x, b.min_y, b.min_z, b.max_x, b.max_y, b.max_z);
    let sw = (bx1 - bx0 + 1) as usize;
    let sh = (by1 - by0 + 1) as usize;
    let sd = (bz1 - bz0 + 1) as usize;
    if sw * sh * sd == 0 || sw * sh * sd > 1_200_000 {
        return 0;
    }
    let turns_cw = ((yaw_deg / 90.0).round() as i32).rem_euclid(4);
    let mut src_grid = vec![0u16; sw * sh * sd];
    let mut rot_map: std::collections::HashMap<u16, u16> = std::collections::HashMap::new();
    for y in by0..=by1 {
        for z in bz0..=bz1 {
            for x in bx0..=bx1 {
                let id = scratch.get_id(x, y, z);
                if id != 0 {
                    let mapped = *rot_map.entry(id).or_insert_with(|| {
                        let spec = scratch.palette.vis(id).full_spec.clone();
                        let tr = if turns_cw == 0 {
                            spec
                        } else {
                            crate::import_world::transform_block_spec(&spec, turns_cw, false, false)
                        };
                        target.palette.get_or_insert(&tr)
                    });
                    let idx =
                        ((y - by0) as usize * sd + (z - bz0) as usize) * sw + (x - bx0) as usize;
                    src_grid[idx] = mapped;
                }
            }
        }
    }
    let rad = yaw_deg.to_radians();
    let (cy, sy) = (rad.cos(), rad.sin());
    let mut min_x = f32::MAX;
    let mut max_x = f32::MIN;
    let mut min_z = f32::MAX;
    let mut max_z = f32::MIN;
    for &lx in &[(bx0 as f32 - cx) - 1.5, (bx1 as f32 - cx) + 1.5] {
        for &lz in &[(bz0 as f32 - cz) - 1.5, (bz1 as f32 - cz) + 1.5] {
            let wx = cx + lx * cy + lz * sy;
            let wz = cz - lx * sy + lz * cy;
            min_x = min_x.min(wx);
            max_x = max_x.max(wx);
            min_z = min_z.min(wz);
            max_z = max_z.max(wz);
        }
    }
    let ix0 = min_x.floor() as i32;
    let ix1 = max_x.ceil() as i32;
    let iz0 = min_z.floor() as i32;
    let iz1 = max_z.ceil() as i32;
    let offsets: &[[f32; 2]] = &[
        [0.0, 0.0],
        [-0.26, -0.26],
        [0.26, -0.26],
        [-0.26, 0.26],
        [0.26, 0.26],
    ];
    let mut placed = 0usize;
    let mut footprint_xz: HashSet<(i32, i32)> = HashSet::new();
    for wy in by0..=by1 {
        let sy_i = (wy - by0) as usize;
        for wz in iz0..=iz1 {
            for wx in ix0..=ix1 {
                let mut chosen = 0u16;
                for &[ox, oz] in offsets {
                    let dx = (wx as f32 + ox) - cx;
                    let dz = (wz as f32 + oz) - cz;
                    let lx = dx * cy - dz * sy;
                    let lz = dx * sy + dz * cy;
                    let sx = (lx + cx).round() as i32 - bx0;
                    let sz = (lz + cz).round() as i32 - bz0;
                    if sx >= 0 && sz >= 0 && (sx as usize) < sw && (sz as usize) < sd {
                        let sid = src_grid[(sy_i * sd + sz as usize) * sw + sx as usize];
                        if sid != 0 {
                            chosen = sid;
                            break;
                        }
                    }
                }
                if chosen != 0 {
                    target.set_id(wx, wy, wz, chosen);
                    placed += 1;
                    if wy <= base_y + 1 {
                        footprint_xz.insert((wx, wz));
                    }
                }
            }
        }
    }
    if auto_ground {
        let gid = target.palette.get_or_insert(ground_block);
        for (wx, wz) in footprint_xz {
            let gy = terrain_ground_y(target, wx, wz, Some(base_y - 1))
                .map(|t| t.0)
                .unwrap_or(base_y - 1);
            for y in gy.max(base_y - 12)..base_y {
                if target.get_id(wx, y, wz) == 0 {
                    target.set_id(wx, y, wz, gid);
                }
            }
        }
    }
    placed
}

/// Full Greybox -> Meso -> Detailed Multi-Wing Macro Massing Compiler!
pub fn build_macro_massing(world: &mut World, args: &Value) -> Value {
    let phase = j_str(args, "phase", "meso").to_lowercase();
    let style = j_str(args, "style", "gothic");
    let mut pal = ArchPalette::for_style(style);
    pal.apply_overrides(args);
    let auto_ground = j_bool(args, "auto_ground", true);
    let grounding_tech = j_str(args, "grounding_technique", "auto");
    let def_base_y = j_i32(args, "base_y", j_i32(args, "y", 64));

    let mut wings: Vec<MassWing> = Vec::new();
    if let Some(arr) = args.get("wings").and_then(|v| v.as_array()) {
        for (i, wv) in arr.iter().enumerate() {
            wings.push(MassWing::from_value(wv, i, def_base_y, style));
        }
    }
    if wings.is_empty() {
        // Sensible default multi-wing L-plan + tower composition around (cx, cz)
        let cx = j_i32(args, "cx", 0);
        let cz = j_i32(args, "cz", 0);
        wings.push(MassWing::from_value(
            &json!({"id":"main_hall","cx":cx,"cz":cz,"w":38,"d":22,"floors":3,"role":"main"}),
            0,
            def_base_y,
            style,
        ));
        wings.push(MassWing::from_value(
            &json!({"id":"east_wing","cx":cx+16,"cz":cz+16,"w":18,"d":26,"floors":2,"role":"wing"}),
            1,
            def_base_y,
            style,
        ));
        wings.push(MassWing::from_value(&json!({"id":"bell_tower","cx":cx-18,"cz":cz-8,"w":12,"d":12,"floors":6,"role":"tower"}), 2, def_base_y, style));
    }

    // Separate courtyard voids from solid wings
    let solid_wings: Vec<&MassWing> = wings
        .iter()
        .filter(|w| w.role != "courtyard_void")
        .collect();
    let voids: Vec<&MassWing> = wings
        .iter()
        .filter(|w| w.role == "courtyard_void")
        .collect();

    if phase == "greybox" || phase == "massing" {
        // Ultra-clean architectural Greybox Massing (colour-coded by structural role!)
        for w in &solid_wings {
            let base_h = ((w.height as f32 * 0.22).round() as i32).max(4);
            let shaft_top = w.base_y + w.height;
            let (b_blk, s_blk, r_blk) = match w.role.as_str() {
                "tower" => ("gray_concrete", "light_gray_concrete", "cyan_terracotta"),
                "bridge" => ("gray_concrete", "smooth_stone", "terracotta"),
                "main" => ("gray_concrete", "white_concrete", "red_terracotta"),
                _ => ("gray_concrete", "calcite", "orange_terracotta"),
            };
            for y in w.base_y..shaft_top {
                let blk = if y < w.base_y + base_h { b_blk } else { s_blk };
                for z in w.z0..=w.z1 {
                    for x in w.x0..=w.x1 {
                        let shell = x == w.x0
                            || x == w.x1
                            || z == w.z0
                            || z == w.z1
                            || y == w.base_y
                            || y == shaft_top - 1;
                        if shell {
                            put(world, x, y, z, blk);
                        } else {
                            put(world, x, y, z, "air");
                        }
                    }
                }
            }
            // Stepped roof silhouette prism
            let roof_h = if w.role == "tower" {
                14
            } else {
                ((w.x1 - w.x0 + 1).min(w.z1 - w.z0 + 1) / 3).clamp(4, 16)
            };
            for ry in 0..roof_h {
                let inset = (ry * ((w.x1 - w.x0).min(w.z1 - w.z0) / 2)) / roof_h.max(1);
                for z in (w.z0 + inset)..=(w.z1 - inset) {
                    for x in (w.x0 + inset)..=(w.x1 - inset) {
                        if x == w.x0 + inset
                            || x == w.x1 - inset
                            || z == w.z0 + inset
                            || z == w.z1 - inset
                            || ry == roof_h - 1
                        {
                            put(world, x, shaft_top + ry, z, r_blk);
                        }
                    }
                }
            }
        }
        // Carve courtyard negative-space voids
        for v in &voids {
            for y in (v.base_y + 1)..=(v.base_y + v.height + 24) {
                for z in v.z0..=v.z1 {
                    for x in v.x0..=v.x1 {
                        put(world, x, y, z, "air");
                    }
                }
            }
            for z in v.z0..=v.z1 {
                for x in v.x0..=v.x1 {
                    put(world, x, v.base_y, z, "light_blue_concrete");
                }
            }
        }
        return json!({
            "kind": "macro_massing",
            "phase": "greybox",
            "wings_built": solid_wings.len(),
            "courtyards_carved": voids.len(),
            "next_step": "Inspect greybox via ouranix_capture_camera(preset='multiscale'), then re-run with phase='meso' or 'detailed'!"
        });
    }

    // Phase == "meso" | "detailed": Full Grounding + Interior Floors + CGA Facades + Multi-Wing Roof!
    let mut grounding_reports = Vec::new();
    let mut roof_wing_specs: Vec<Value> = Vec::new();
    let mut rotated_wings_count = 0usize;

    // Helper closure: build a single wing's floors, stairwell, 4 CGA facades, eave collar, and optional tower spire into `dst`
    let build_wing_body = |dst: &mut World, w: &MassWing, skip_ground: bool| -> Option<Value> {
        let g_rep = if auto_ground && !skip_ground && w.role != "bridge" {
            let g_args = json!({
                "x0": w.x0, "z0": w.z0, "x1": w.x1, "z1": w.z1,
                "floor_y": w.base_y,
                "technique": grounding_tech,
                "style": style,
                "palette": args.get("palette").cloned().unwrap_or(json!({}))
            });
            Some(build_site_grounding(dst, &g_args))
        } else {
            None
        };

        // Clear interior air & install walkable story floor slabs + warm ceiling lanterns
        let inset = (w.relief_depth - 1).clamp(1, 4);
        let ix0 = (w.x0 + inset).min(w.x1 - 1);
        let ix1 = (w.x1 - inset).max(w.x0 + 1);
        let iz0 = (w.z0 + inset).min(w.z1 - 1);
        let iz1 = (w.z1 - inset).max(w.z0 + 1);

        if w.role == "bridge" {
            // Arched sky-bridge deck, vaulted underside & parapets
            let along_x = (w.x1 - w.x0) >= (w.z1 - w.z0);
            let span = if along_x {
                w.x1 - w.x0 + 1
            } else {
                w.z1 - w.z0 + 1
            };
            for z in w.z0..=w.z1 {
                for x in w.x0..=w.x1 {
                    let edge = if along_x {
                        z == w.z0 || z == w.z1
                    } else {
                        x == w.x0 || x == w.x1
                    };
                    put(
                        dst,
                        x,
                        w.base_y,
                        z,
                        if edge { &pal.trim } else { &pal.floor },
                    );
                    if edge {
                        put(dst, x, w.base_y + 1, z, &wall_for(&pal.trim));
                        let u = if along_x { x - w.x0 } else { z - w.z0 };
                        if u % 5 == 0 {
                            put(dst, x, w.base_y + 2, z, &pal.pillar);
                            put(dst, x, w.base_y + 3, z, &pal.light);
                        }
                    }
                    let u = if along_x { x - w.x0 } else { z - w.z0 };
                    let t = ((u as f32 / (span.max(1) as f32)) * 2.0 - 1.0).abs();
                    let arch_drop = (t * t * 5.0).round() as i32;
                    for d_y in 1..=arch_drop {
                        put(
                            dst,
                            x,
                            w.base_y - d_y,
                            z,
                            if edge {
                                &pal.dark_stone
                            } else {
                                &pal.base_stone
                            },
                        );
                    }
                }
            }
            return g_rep;
        }

        // Solid ground floor plate under entire wing footprint so rotated/ungrounded scratch wings have clean base floors
        for z in w.z0..=w.z1 {
            for x in w.x0..=w.x1 {
                put(dst, x, w.base_y, z, &pal.floor);
            }
        }

        // Walkable interior floors & vertical staircase core
        for y in (w.base_y + 1)..(w.base_y + w.height) {
            let rel_y = y - w.base_y;
            let is_floor = rel_y > 0 && rel_y % w.floor_h == 0 && y < w.base_y + w.height - 3;
            for z in iz0..=iz1 {
                for x in ix0..=ix1 {
                    if is_floor {
                        put(dst, x, y, z, &pal.floor);
                    } else {
                        put(dst, x, y, z, "air");
                    }
                }
            }
            // Warm interior lighting grid just below each ceiling slab
            if rel_y % w.floor_h == w.floor_h - 1 && y < w.base_y + w.height - 2 {
                let mut lx = ix0 + 3;
                while lx <= ix1 - 2 {
                    let mut lz = iz0 + 3;
                    while lz <= iz1 - 2 {
                        put(dst, lx, y, lz, "lantern[hanging=true]");
                        lz += 7;
                    }
                    lx += 7;
                }
            }
        }

        // Compact walkable interior spiral stairwell inside each wing/tower (eliminates unreachable floors!)
        let st_cx = (ix0 + ix1) / 2;
        let st_cz = (iz0 + iz1) / 2;
        if ix1 - ix0 >= 4 && iz1 - iz0 >= 4 {
            let dirs = [
                (1, 0, "south"),
                (0, 1, "west"),
                (-1, 0, "north"),
                (0, -1, "east"),
            ];
            for step_y in 1..(w.height - 4) {
                let wy = w.base_y + step_y;
                put(dst, st_cx, wy, st_cz, &pal.pillar);
                let (dx, dz, sf) = dirs[(step_y as usize) % 4];
                for hy in 0..=3 {
                    if wy + hy < w.base_y + w.height - 1 {
                        put(dst, st_cx + dx, wy + hy, st_cz + dz, "air");
                    }
                }
                put(
                    dst,
                    st_cx + dx,
                    wy,
                    st_cz + dz,
                    &stair_for(&pal.trim, sf, "bottom"),
                );
            }
        }

        // 2. Build all 4 Meso CGA Facades on each solid wing!
        let faces = [
            (
                "south",
                json!({"x0": w.x0, "x1": w.x1, "z0": w.z1, "facing": "south"}),
            ),
            (
                "north",
                json!({"x0": w.x0, "x1": w.x1, "z0": w.z0, "facing": "north"}),
            ),
            (
                "east",
                json!({"z0": w.z0, "z1": w.z1, "x0": w.x1, "facing": "east"}),
            ),
            (
                "west",
                json!({"z0": w.z0, "z1": w.z1, "x0": w.x0, "facing": "west"}),
            ),
        ];
        for (_fname, fbase) in faces {
            let mut fa = fbase;
            fa["y0"] = json!(w.base_y);
            fa["height"] = json!(w.height);
            fa["relief_depth"] = json!(w.relief_depth);
            fa["floors"] = json!(w.floors);
            fa["arch_style"] = json!(w.arch_style);
            fa["bay_rhythm"] = json!(w.bay_rhythm);
            fa["style"] = json!(style);
            fa["ground_portal"] = json!(w.role == "main" || w.role == "tower");
            fa["miter_corners"] = json!(true);
            if let Some(p) = args.get("palette") {
                fa["palette"] = p.clone();
            }
            build_cga_facade(dst, &fa);
        }

        // Seal perimeter wall-to-eave collar ring at y = w.base_y + w.height - 1 across recessed relief depth
        // so deep CGA relief pockets never leave horizontal wall-to-roof air slits!
        let collar_y = w.base_y + w.height - 1;
        for z in w.z0..=w.z1 {
            for x in w.x0..=w.x1 {
                if (x < ix0 || x > ix1 || z < iz0 || z > iz1) && dst.get_id(x, collar_y, z) == 0 {
                    put(dst, x, collar_y, z, &pal.cornice);
                }
            }
        }

        // 3. Tower spire crown (with full square-to-circle watertight corner deck!)
        if w.role == "tower" {
            let eave_y = w.base_y + w.height;
            let cx = (w.x0 + w.x1) / 2;
            let cz = (w.z0 + w.z1) / 2;
            let r_max = ((w.x1 - w.x0 + 1).min(w.z1 - w.z0 + 1) as f32 * 0.5 + 1.0).max(3.0);
            // Close the full square tower ceiling deck at `eave_y` so the 4 square corners outside the circular
            // spire cone NEVER leave gaping open-sky holes straight down into the stairwell!
            for z in w.z0..=w.z1 {
                for x in w.x0..=w.x1 {
                    let on_edge = x == w.x0 || x == w.x1 || z == w.z0 || z == w.z1;
                    put(
                        dst,
                        x,
                        eave_y,
                        z,
                        if on_edge { &pal.trim } else { &pal.soffit },
                    );
                }
            }
            let spire_h = (r_max * 2.8).round() as i32;
            for sy in 0..=spire_h {
                let t = sy as f32 / (spire_h.max(1) as f32);
                let t_next = ((sy + 1).min(spire_h) as f32) / (spire_h.max(1) as f32);
                let r_cur = r_max * (1.0 - t).powf(1.25);
                let r_next = if sy == spire_h {
                    0.0
                } else {
                    r_max * (1.0 - t_next).powf(1.25)
                };
                let inner_r = if sy == spire_h {
                    0.0
                } else {
                    (r_cur - 1.4).min(r_next - 0.5).max(0.0)
                };
                let ri = (r_cur + 0.35).ceil() as i32;
                for dz in -ri..=ri {
                    for dx in -ri..=ri {
                        let dist = (dx as f32).hypot(dz as f32);
                        if dist <= r_cur + 0.35 && dist >= inner_r {
                            let is_rib = dx == 0 || dz == 0 || dx.abs() == dz.abs();
                            put(
                                dst,
                                cx + dx,
                                eave_y + sy,
                                cz + dz,
                                if is_rib { &pal.ridge } else { &pal.roof },
                            );
                        }
                    }
                }
            }
            // Finial needle
            for fy in 1..=5 {
                put(
                    dst,
                    cx,
                    eave_y + spire_h + fy,
                    cz,
                    if fy <= 2 { &pal.ridge } else { "lightning_rod" },
                );
            }
        }
        g_rep
    };

    // 1. Build every solid wing (axis-aligned directly into `world`; oblique `yaw != 0` via scratch + watertight rotation!)
    let mut axis_wings: Vec<&MassWing> = Vec::new();
    for w in &solid_wings {
        if w.yaw.abs() >= 1.0 {
            let mut scratch = world.new_scratch_from();
            let _ = build_wing_body(&mut scratch, w, true);
            if w.role != "tower" && w.role != "bridge" {
                let single_roof = json!({
                    "style": style,
                    "wings": [{
                        "x0": w.x0, "z0": w.z0, "x1": w.x1, "z1": w.z1,
                        "eave_y": w.base_y + w.height,
                        "ridge_axis": w.ridge_axis,
                        "pitch_deg": w.roof_pitch_deg,
                        "profile": w.roof_profile,
                        "overhang": w.eave_depth,
                        "corner_lift": w.corner_lift,
                        "dormer_every": if phase == "detailed" { 10 } else { 0 }
                    }],
                    "palette": args.get("palette").cloned().unwrap_or(json!({}))
                });
                let _ = build_multi_wing_roof(&mut scratch, &single_roof);
            }
            let wcx = (w.x0 + w.x1) as f32 * 0.5;
            let wcz = (w.z0 + w.z1) as f32 * 0.5;
            let _ = stamp_rotated_wing(
                &scratch,
                world,
                (wcx, w.base_y, wcz),
                w.yaw,
                &pal.base_stone,
                auto_ground && w.role != "bridge",
            );
            rotated_wings_count += 1;
            continue;
        }
        if let Some(gr) = build_wing_body(world, w, false) {
            grounding_reports.push(gr);
        }
        if w.role != "tower" && w.role != "bridge" {
            roof_wing_specs.push(json!({
                "x0": w.x0, "z0": w.z0, "x1": w.x1, "z1": w.z1,
                "eave_y": w.base_y + w.height,
                "ridge_axis": w.ridge_axis,
                "pitch_deg": w.roof_pitch_deg,
                "profile": w.roof_profile,
                "overhang": w.eave_depth,
                "corner_lift": w.corner_lift,
                "dormer_every": if phase == "detailed" { 10 } else { 0 }
            }));
        }
        axis_wings.push(w);
    }

    // 4. Open interior passages where two axis-aligned solid wings intersect (so L/T/U/Cross halls flow cleanly!)
    for i in 0..axis_wings.len() {
        for j in (i + 1)..axis_wings.len() {
            let a = axis_wings[i];
            let b = axis_wings[j];
            if a.role == "bridge" || b.role == "bridge" {
                continue;
            }
            let ox0 = a.x0.max(b.x0) + 2;
            let ox1 = a.x1.min(b.x1) - 2;
            let oz0 = a.z0.max(b.z0) + 2;
            let oz1 = a.z1.min(b.z1) - 2;
            let oy0 = a.base_y.max(b.base_y) + 1;
            let oy1 = (a.base_y + a.height).min(b.base_y + b.height) - 2;
            if ox0 <= ox1 && oz0 <= oz1 && oy0 <= oy1 {
                for y in oy0..=oy1 {
                    let is_floor = (y - a.base_y) % a.floor_h == 0;
                    for z in oz0..=oz1 {
                        for x in ox0..=ox1 {
                            if is_floor {
                                put(world, x, y, z, &pal.floor);
                            } else {
                                put(world, x, y, z, "air");
                            }
                        }
                    }
                }
            }
        }
    }

    // 5. Solve Unified Multi-Wing Intersecting Valley Roof across all non-tower wings!
    let roof_report = if !roof_wing_specs.is_empty() {
        let r_args = json!({
            "style": style,
            "wings": roof_wing_specs,
            "palette": args.get("palette").cloned().unwrap_or(json!({}))
        });
        build_multi_wing_roof(world, &r_args)
    } else {
        json!(null)
    };

    // 6. Carve & Landscape Courtyard Negative-Space Voids (Paved Plaza + Focal Reflecting Pool)
    for v in &voids {
        for y in (v.base_y + 1)..=(v.base_y + v.height + 24) {
            for z in v.z0..=v.z1 {
                for x in v.x0..=v.x1 {
                    put(world, x, y, z, "air");
                }
            }
        }
        let cx = (v.x0 + v.x1) / 2;
        let cz = (v.z0 + v.z1) / 2;
        let pool_r = ((v.x1 - v.x0).min(v.z1 - v.z0) / 4).clamp(2, 6);
        for z in v.z0..=v.z1 {
            for x in v.x0..=v.x1 {
                let d_pool = (x - cx).abs().max((z - cz).abs());
                if d_pool < pool_r {
                    put(world, x, v.base_y - 1, z, &pal.dark_stone);
                    put(world, x, v.base_y, z, "water[level=0]");
                } else if d_pool == pool_r {
                    put(world, x, v.base_y, z, &pal.trim);
                    put(world, x, v.base_y + 1, z, &slab_for(&pal.trim, "bottom"));
                } else {
                    let pat = ((x + z) & 1) == 0;
                    put(
                        world,
                        x,
                        v.base_y,
                        z,
                        if pat { &pal.floor } else { &pal.base_stone },
                    );
                }
            }
        }
    }

    let wing_ids: Vec<&str> = solid_wings.iter().map(|w| w.id.as_str()).collect();
    json!({
        "kind": "macro_massing",
        "phase": phase,
        "style": style,
        "wing_ids": wing_ids,
        "wings_built": solid_wings.len(),
        "rotated_wings": rotated_wings_count,
        "courtyards_landscaped": voids.len(),
        "grounding": grounding_reports,
        "unified_roof": roof_report
    })
}

// ============================================================================
// Pillar 3: Organic Urban Parcel Fabric & Street-Front Compiler
// ============================================================================

/// Subdivides curved street corridors into contiguous party-wall attached parcels
/// (eliminating "scattered toy-house grid" look in large cities!).
pub fn build_urban_parcel_fabric(world: &mut World, args: &Value) -> Value {
    let style = j_str(args, "style", "medieval_timber");
    let side_mode = j_str(args, "side", "both").to_lowercase();
    let road_width = j_i32(args, "road_width", 7).clamp(3, 15);
    let pave_road = j_bool(args, "pave_road", true);
    let seed = args.get("seed").and_then(|v| v.as_u64()).unwrap_or(10901);
    let mut rng = Rng64::new(seed);

    let parse_range = |key: &str, d0: i32, d1: i32| -> (i32, i32) {
        if let Some(arr) = args.get(key).and_then(|v| v.as_array())
            && arr.len() >= 2
        {
            let a = arr[0].as_i64().unwrap_or(d0 as i64) as i32;
            let b = arr[1].as_i64().unwrap_or(d1 as i64) as i32;
            return (a.min(b), a.max(b));
        }
        (d0, d1)
    };
    let (pw_min, pw_max) = parse_range("parcel_width_range", 7, 13);
    let (pd_min, pd_max) = parse_range("parcel_depth_range", 8, 13);
    let (fl_min, fl_max) = parse_range("floors_range", 2, 4);
    let alley_prob = j_f32(args, "courtyard_gap_prob", 0.16).clamp(0.0, 0.45);
    let yaw_jitter_deg = j_f32(args, "yaw_jitter_deg", 6.0).clamp(0.0, 22.0);
    let setback_jitter = j_f32(args, "setback_jitter", 1.5).clamp(0.0, 4.0);

    // Parse road centerline polyline
    let mut pts: Vec<(f32, f32)> = Vec::new();
    if let Some(arr) = args.get("road_points").and_then(|v| v.as_array()) {
        for p in arr {
            if let Some(pa) = p.as_array()
                && pa.len() >= 2
            {
                let x = pa[0].as_f64().unwrap_or(0.0) as f32;
                let z = pa[1].as_f64().unwrap_or(0.0) as f32;
                pts.push((x, z));
            }
        }
    }
    if pts.len() < 2 {
        let cx = j_i32(args, "cx", 0) as f32;
        let cz = j_i32(args, "cz", 0) as f32;
        // Authentic organic S-curve street centerline (breaks sterile 0°/90° grid alignment by default!)
        pts = vec![
            (cx - 34.0, cz - 8.0),
            (cx - 10.0, cz + 10.0),
            (cx + 12.0, cz - 8.0),
            (cx + 34.0, cz + 6.0),
        ];
    }

    // Resample polyline at 1-block arc-length steps
    let mut samples: Vec<(f32, f32, f32, f32)> = Vec::new(); // (x, z, tx, tz)
    for seg in pts.windows(2) {
        let (x0, z0) = seg[0];
        let (x1, z1) = seg[1];
        let dx = x1 - x0;
        let dz = z1 - z0;
        let len = dx.hypot(dz).max(0.001);
        let steps = (len.ceil() as usize).max(1);
        let tx = dx / len;
        let tz = dz / len;
        for i in 0..steps {
            let t = i as f32 / steps as f32;
            samples.push((x0 + dx * t, z0 + dz * t, tx, tz));
        }
    }
    if let Some(&(lx, lz)) = pts.last() {
        let (tx, tz) = samples.last().map(|s| (s.2, s.3)).unwrap_or((1.0, 0.0));
        samples.push((lx, lz, tx, tz));
    }
    let road_len = samples.len();

    let mut base_pal = ArchPalette::for_style(style);
    base_pal.apply_overrides(args);

    // Style-specific roof & wall variant palettes for natural organic district variety
    let roof_variants: &[&str] = match style {
        "tang_song" | "chinese" => &[
            "deepslate_tiles",
            "dark_prismarine",
            "polished_deepslate",
            "gray_terracotta",
        ],
        "japanese_machiya" | "japanese" => &[
            "deepslate_tiles",
            "deepslate_bricks",
            "blackstone",
            "oxidized_cut_copper",
        ],
        "victorian_mansard" | "steampunk" => &[
            "oxidized_cut_copper",
            "weathered_cut_copper",
            "deepslate_tiles",
            "tuff_bricks",
        ],
        "desert_adobe" | "desert" => &[
            "smooth_sandstone",
            "cut_sandstone",
            "terracotta",
            "mud_bricks",
        ],
        "cyberpunk_kowloon" | "cyberpunk" => &[
            "deepslate_tiles",
            "gray_concrete",
            "cyan_terracotta",
            "polished_blackstone",
        ],
        "modern_coastal" | "modern" => &[
            "white_concrete",
            "smooth_stone",
            "smooth_quartz",
            "light_gray_concrete",
        ],
        _ => &[
            "spruce_planks",
            "deepslate_tiles",
            "terracotta",
            "bricks",
            "dark_oak_planks",
        ],
    };
    let wall_variants: &[&str] = match style {
        "tang_song" | "chinese" => &["white_concrete", "calcite", "diorite", "red_terracotta"],
        "japanese_machiya" | "japanese" => {
            &["calcite", "spruce_planks", "diorite", "stripped_spruce_log"]
        }
        "victorian_mansard" | "steampunk" => &["bricks", "mud_bricks", "tuff_bricks", "terracotta"],
        "desert_adobe" | "desert" => &[
            "smooth_sandstone",
            "mud_bricks",
            "sandstone",
            "white_terracotta",
        ],
        "cyberpunk_kowloon" | "cyberpunk" => &[
            "gray_concrete",
            "light_gray_concrete",
            "cyan_terracotta",
            "tuff_bricks",
        ],
        "modern_coastal" | "modern" => &[
            "white_concrete",
            "calcite",
            "smooth_stone",
            "stripped_jungle_log",
        ],
        _ => &[
            "calcite",
            "white_terracotta",
            "stripped_birch_log",
            "light_gray_terracotta",
            "smooth_sandstone",
        ],
    };

    // 1. Pave curved street following real terrain with curb edging & spaced lamps
    let half_rw = road_width as f32 * 0.5;
    if pave_road {
        let mut paved_xz: HashSet<(i32, i32)> = HashSet::new();
        for (si, &(rx, rz, tx, tz)) in samples.iter().enumerate() {
            let nx = -tz;
            let nz = tx;
            let mut off = -half_rw;
            while off <= half_rw + 0.01 {
                let wx = (rx + nx * off).round() as i32;
                let wz = (rz + nz * off).round() as i32;
                if paved_xz.insert((wx, wz))
                    && let Some((gy, wat)) = terrain_ground_y(world, wx, wz, None)
                    && !wat
                {
                    let is_curb = off.abs() >= half_rw - 0.65;
                    let mat = if is_curb {
                        &base_pal.trim
                    } else if ((wx * 7 + wz * 13) & 3) == 0 {
                        &base_pal.dark_stone
                    } else {
                        &base_pal.base_stone
                    };
                    put(world, wx, gy, wz, mat);
                    // Clear 5 blocks air above street
                    for ay in 1..=5 {
                        put(world, wx, gy + ay, wz, "air");
                    }
                }
                off += 0.5;
            }
            // Streetlamp along alternate curbs every 13 blocks
            if si % 13 == 6 {
                let side_s = if (si / 13) % 2 == 0 { 1.0 } else { -1.0 };
                let lx = (rx + nx * (half_rw - 0.3) * side_s).round() as i32;
                let lz = (rz + nz * (half_rw - 0.3) * side_s).round() as i32;
                if let Some((gy, false)) = terrain_ground_y(world, lx, lz, None) {
                    put(world, lx, gy + 1, lz, &wall_for(&base_pal.dark_stone));
                    put(world, lx, gy + 2, lz, &base_pal.fence);
                    put(world, lx, gy + 3, lz, &base_pal.fence);
                    put(world, lx, gy + 4, lz, &base_pal.light);
                }
            }
        }
    }

    // 2. Subdivide left & right street fronts into contiguous party-wall attached parcels!
    let sides: Vec<f32> = match side_mode.as_str() {
        "left" => vec![-1.0],
        "right" => vec![1.0],
        _ => vec![-1.0, 1.0],
    };

    let mut parcels_built = 0usize;
    let mut alleys_carved = 0usize;
    let mut parcel_records: Vec<Value> = Vec::new();
    let has_jetty = matches!(
        style,
        "medieval_timber" | "gothic" | "tang_song" | "japanese_machiya" | "victorian_mansard"
    );

    for side_sign in sides {
        let mut s_idx: usize = 2;
        while s_idx + (pw_min as usize) < road_len.saturating_sub(2) {
            // Deliberate negative-space cross-alley or pocket courtyard!
            if parcels_built > 0 && rng.next_f32() < alley_prob {
                let gap = rng.range_i32(3, 5) as usize;
                s_idx += gap;
                alleys_carved += 1;
                continue;
            }

            let pw = rng
                .range_i32(pw_min, pw_max)
                .min((road_len - 2 - s_idx) as i32);
            if pw < 5 {
                break;
            }
            let pd = rng.range_i32(pd_min, pd_max);
            let floors = rng.range_i32(fl_min, fl_max);
            let floor_h = 4;
            let wall_h = floors * floor_h;

            // Anchor at midpoint of this parcel along the curved road, adding controlled organic yaw & setback entropy!
            let mid_i = (s_idx + (pw as usize) / 2).min(road_len - 1);
            let (rx, rz, raw_tx, raw_tz) = samples[mid_i];
            let jitter_rad = ((rng.next_f32() * 2.0 - 1.0) * yaw_jitter_deg).to_radians();
            let (jc, js) = (jitter_rad.cos(), jitter_rad.sin());
            let tx = raw_tx * jc - raw_tz * js;
            let tz = raw_tx * js + raw_tz * jc;
            let nx = -tz * side_sign;
            let nz = tx * side_sign;

            let front_off = half_rw + 1.0 + rng.next_f32() * setback_jitter;
            let pcx = rx + nx * (front_off + pd as f32 * 0.5);
            let pcz = rz + nz * (front_off + pd as f32 * 0.5);

            // Sample parcel ground Y across its oriented footprint
            let mut min_gy = i32::MAX;
            let mut max_gy = i32::MIN;
            let mut water_hit = false;
            for lv in 0..=pd {
                for lu in 0..=pw {
                    let u_off = lu as f32 - pw as f32 * 0.5;
                    let v_off = lv as f32 - pd as f32 * 0.5;
                    let wx = (pcx + tx * u_off + nx * v_off).round() as i32;
                    let wz = (pcz + tz * u_off + nz * v_off).round() as i32;
                    if let Some((gy, wat)) = terrain_ground_y(world, wx, wz, None) {
                        if wat {
                            water_hit = true;
                        }
                        min_gy = min_gy.min(gy);
                        max_gy = max_gy.max(gy);
                    }
                }
            }
            if water_hit || min_gy == i32::MAX {
                s_idx += pw as usize;
                continue;
            }

            // Street-side curb height sets ground floor naturally (no giant floating plinth!)
            let curb_x = (rx + nx * front_off).round() as i32;
            let curb_z = (rz + nz * front_off).round() as i32;
            let curb_y = terrain_ground_y(world, curb_x, curb_z, None)
                .map(|t| t.0)
                .unwrap_or(max_gy);
            let base_y = (curb_y + 1).max(min_gy + 1);

            let roof_mat = roof_variants[(rng.next_u64() as usize) % roof_variants.len()];
            let wall_mat = wall_variants[(rng.next_u64() as usize) % wall_variants.len()];
            let awning_mat = if (parcels_built & 1) == 0 {
                &base_pal.awning_a
            } else {
                &base_pal.awning_b
            };
            let gable_faces_street = (rng.next_u64() & 1) == 0;
            let roof_h = if matches!(
                style,
                "desert_adobe" | "modern_coastal" | "cyberpunk_kowloon"
            ) {
                2
            } else {
                (pw.min(pd) / 2 + 1).clamp(3, 7)
            };

            // Watertight 2x2 supersampled rasterization into the parcel's exact oriented frame!
            // Half-step (0.5) guarantees zero diagonal pinholes on ANY curved road angle!
            let total_h = wall_h + roof_h + 2;
            let u_half = pw as f32 * 0.5;
            let v_half = pd as f32 * 0.5;

            let steps_u = (pw + 2) * 2;
            let steps_v = (pd + 4) * 2;
            for sv in -2..=steps_v {
                let lv = (sv as f32) * 0.5; // 0 = street front, pd = rear
                for su in -1..=steps_u {
                    let lu = (su as f32) * 0.5; // 0..pw along street
                    let wx = (pcx + tx * (lu - u_half) + nx * (lv - v_half)).round() as i32;
                    let wz = (pcz + tz * (lu - u_half) + nz * (lv - v_half)).round() as i32;

                    let in_base_u = lu >= -0.05 && lu <= pw as f32 + 0.05;
                    let in_base_v = lv >= -0.05 && lv <= pd as f32 + 0.05;
                    let in_jetty_v =
                        lv >= (if has_jetty { -1.05 } else { -0.05 }) && lv <= pd as f32 + 0.05;
                    let in_roof_u = lu >= -0.6 && lu <= pw as f32 + 0.6;
                    let in_roof_v =
                        lv >= (if has_jetty { -1.6 } else { -0.6 }) && lv <= pd as f32 + 0.6;

                    if !in_roof_u || !in_roof_v {
                        continue;
                    }

                    // Grounding below base_y down to real ground (open arched cellar on steep drop!)
                    if in_base_u && in_base_v {
                        let gy = terrain_ground_y(world, wx, wz, Some(base_y))
                            .map(|t| t.0)
                            .unwrap_or(min_gy);
                        let on_edge = lu <= 0.6
                            || lu >= pw as f32 - 0.6
                            || lv <= 0.6
                            || lv >= pd as f32 - 0.6;
                        for y in gy..base_y {
                            let drop_h = base_y - y;
                            let is_open_arch = !on_edge
                                || (drop_h <= 3
                                    && (base_y - gy) >= 5
                                    && (lu - u_half).abs() < u_half * 0.45
                                    && lv >= pd as f32 - 0.7);
                            if !is_open_arch {
                                put(
                                    world,
                                    wx,
                                    y,
                                    wz,
                                    if on_edge {
                                        &base_pal.dark_stone
                                    } else {
                                        &base_pal.base_stone
                                    },
                                );
                            }
                        }
                        put(world, wx, base_y, wz, &base_pal.floor);
                    }

                    // Ground floor (vy = 1..floor_h) + Upper floors (vy = floor_h+1..wall_h)
                    for vy in 1..=total_h {
                        let wy = base_y + vy;
                        if vy <= wall_h {
                            let is_ground = vy <= floor_h;
                            if is_ground && !(in_base_u && in_base_v) {
                                // Ground floor shop awning overhanging street at vy == floor_h!
                                if vy == floor_h && in_base_u && (-1.2..0.0).contains(&lv) {
                                    let stripe = (lu.floor() as i32) & 1 == 0;
                                    put(
                                        world,
                                        wx,
                                        wy,
                                        wz,
                                        if stripe {
                                            awning_mat
                                        } else {
                                            &base_pal.awning_b
                                        },
                                    );
                                }
                                continue;
                            }
                            if !is_ground && !(in_base_u && in_jetty_v) {
                                continue;
                            }

                            let v_front = if is_ground {
                                0.0
                            } else if has_jetty {
                                -1.0
                            } else {
                                0.0
                            };
                            let on_front = (lv - v_front).abs() <= 0.65;
                            let on_rear = (lv - pd as f32).abs() <= 0.65;
                            let on_side = lu <= 0.65 || lu >= pw as f32 - 0.65;
                            let on_shell = on_front || on_rear || on_side;
                            let is_corner = (on_front || on_rear) && on_side;
                            let is_floor_beam = vy % floor_h == 0;

                            if !on_shell {
                                if is_floor_beam {
                                    put(world, wx, wy, wz, &base_pal.floor);
                                } else {
                                    put(world, wx, wy, wz, "air");
                                }
                                continue;
                            }

                            // Street front doorway & shop window on ground floor; framed upper windows!
                            let in_door =
                                is_ground && on_front && (lu - u_half).abs() <= 0.85 && vy <= 3;
                            let local_fy = (vy - 1) % floor_h;
                            let win_u_slot = ((lu - 1.5).floor() as i32).rem_euclid(3) == 1;
                            let in_window = !is_corner
                                && (on_front || on_rear)
                                && !is_floor_beam
                                && (local_fy == 1 || local_fy == 2)
                                && win_u_slot
                                && lu > 1.2
                                && lu < pw as f32 - 1.2;

                            if in_door {
                                put(
                                    world,
                                    wx,
                                    wy,
                                    wz,
                                    if vy == 3 { &base_pal.trim } else { "air" },
                                );
                            } else if is_corner || is_floor_beam {
                                put(
                                    world,
                                    wx,
                                    wy,
                                    wz,
                                    if is_ground {
                                        &base_pal.base_stone
                                    } else {
                                        &base_pal.wood
                                    },
                                );
                            } else if in_window {
                                put(world, wx, wy, wz, &base_pal.glass);
                            } else if is_ground {
                                put(world, wx, wy, wz, &base_pal.base_stone);
                            } else {
                                put(world, wx, wy, wz, wall_mat);
                            }
                        } else {
                            // Roof volume above wall_h
                            let ry = (vy - wall_h) as f32;
                            if matches!(
                                style,
                                "desert_adobe" | "modern_coastal" | "cyberpunk_kowloon"
                            ) {
                                // Flat roof with crenellated parapet & rooftop accent (badgir / pergola / HVAC)
                                if ry <= 1.0 && in_base_u && in_jetty_v {
                                    let on_edge = lu <= 0.7
                                        || lu >= pw as f32 - 0.7
                                        || lv <= 0.7
                                        || lv >= pd as f32 - 0.7;
                                    if on_edge {
                                        put(world, wx, wy, wz, &base_pal.trim);
                                    }
                                } else if ry <= 2.0
                                    && style == "desert_adobe"
                                    && in_base_u
                                    && in_base_v
                                {
                                    let on_edge = lu <= 0.7
                                        || lu >= pw as f32 - 0.7
                                        || lv <= 0.7
                                        || lv >= pd as f32 - 0.7;
                                    if on_edge && (((lu + lv).floor() as i32) & 1 == 0) {
                                        put(world, wx, wy, wz, &slab_for(&base_pal.trim, "bottom"));
                                    }
                                }
                            } else {
                                // Sloped gable/hip roof aligned cleanly to the curved street!
                                let (dist_ridge, half_span) = if gable_faces_street {
                                    ((lu - u_half).abs(), u_half + 0.6)
                                } else {
                                    (
                                        (lv - v_half).abs(),
                                        v_half + (if has_jetty { 1.6 } else { 0.6 }),
                                    )
                                };
                                let s = (dist_ridge / half_span.max(1.0)).clamp(0.0, 1.0);
                                let target_ry = if matches!(style, "tang_song" | "japanese_machiya")
                                {
                                    roof_h as f32 * (1.0 - s).powf(1.45)
                                } else {
                                    roof_h as f32 * (1.0 - s)
                                };
                                if (ry - target_ry).abs() <= 0.75 {
                                    let is_ridge = dist_ridge <= 0.75;
                                    put(
                                        world,
                                        wx,
                                        wy,
                                        wz,
                                        if is_ridge { &base_pal.ridge } else { roof_mat },
                                    );
                                } else if ry < target_ry && in_base_u && in_jetty_v {
                                    // Gable triangle wall closure at exposed ends
                                    let on_gable = if gable_faces_street {
                                        (lv - (if has_jetty { -1.0 } else { 0.0 })).abs() <= 0.65
                                            || (lv - pd as f32).abs() <= 0.65
                                    } else {
                                        lu <= 0.65 || lu >= pw as f32 - 0.65
                                    };
                                    if on_gable {
                                        put(world, wx, wy, wz, wall_mat);
                                    }
                                }
                            }
                        }
                    }
                }
            }

            // Chimney / Badgir rooftop accent breaking the fifth facade
            let ch_x = (pcx + tx * (u_half * 0.45) + nx * (v_half * 0.35)).round() as i32;
            let ch_z = (pcz + tz * (u_half * 0.45) + nz * (v_half * 0.35)).round() as i32;
            for cy in (base_y + wall_h)..=(base_y + wall_h + roof_h + 2) {
                put(world, ch_x, cy, ch_z, &base_pal.dark_stone);
            }

            parcels_built += 1;
            parcel_records.push(json!({
                "center": [pcx.round() as i32, base_y, pcz.round() as i32],
                "width": pw, "depth": pd, "floors": floors,
                "wall": wall_mat, "roof": roof_mat
            }));

            // Advance by pw - 1 so adjacent houses share a 1-block PARTY WALL (共享山墙)!
            s_idx += (pw - 1).max(3) as usize;
        }
    }

    // Optional Lynch 5-Elements Urban Settlement Sequence (`settlement_layout=true`):
    // Carves a formal Node Plaza & Focal Landmark Tower/Obelisk at the climax end of the curved street!
    let settlement_layout = j_bool(args, "settlement_layout", false);
    let mut lynch_node_landmark: Option<Value> = None;
    if settlement_layout && !samples.is_empty() {
        let (ex, ez, tx, tz) = *samples.last().unwrap();
        let node_cx = (ex + tx * 8.0).round() as i32;
        let node_cz = (ez + tz * 8.0).round() as i32;
        let node_y = terrain_ground_y(world, node_cx, node_cz, None)
            .map(|t| t.0)
            .unwrap_or(64);
        let pr = 7i32;
        for dz in -pr..=pr {
            for dx in -pr..=pr {
                let d2 = dx * dx + dz * dz;
                if d2 <= pr * pr {
                    let px = node_cx + dx;
                    let pz = node_cz + dz;
                    put(
                        world,
                        px,
                        node_y,
                        pz,
                        if d2 <= 9 {
                            &base_pal.trim
                        } else {
                            &base_pal.floor
                        },
                    );
                    for cy in 1..=14 {
                        put(world, px, node_y + cy, pz, "air");
                    }
                    if d2 >= (pr - 1) * (pr - 1) && ((dx.abs() + dz.abs()) % 4 == 0) {
                        put(world, px, node_y + 1, pz, &wall_for(&base_pal.base_stone));
                        put(world, px, node_y + 2, pz, &base_pal.light);
                    }
                }
            }
        }
        // Focal Landmark Obelisk / Clock-Pillar anchoring the Node Plaza
        for dz in -1..=1 {
            for dx in -1..=1 {
                put(
                    world,
                    node_cx + dx,
                    node_y + 1,
                    node_cz + dz,
                    &base_pal.dark_stone,
                );
                put(
                    world,
                    node_cx + dx,
                    node_y + 2,
                    node_cz + dz,
                    &base_pal.base_stone,
                );
            }
        }
        let trim_wall = wall_for(&base_pal.trim);
        for ly in 3..=15 {
            put(
                world,
                node_cx,
                node_y + ly,
                node_cz,
                if ly <= 9 {
                    &base_pal.pillar
                } else {
                    &trim_wall
                },
            );
        }
        put(world, node_cx, node_y + 16, node_cz, &base_pal.ridge);
        put(world, node_cx, node_y + 17, node_cz, "lightning_rod");
        lynch_node_landmark = Some(json!({
            "node_plaza_center": [node_cx, node_y, node_cz],
            "node_radius": pr,
            "landmark_top_y": node_y + 17,
            "sequence": "narrow_street_path -> curved_edge -> node_plaza -> focal_landmark"
        }));
    }

    json!({
        "kind": "urban_parcel_fabric",
        "style": style,
        "seed": seed,
        "road_length_blocks": road_len,
        "parcels_built": parcels_built,
        "alleys_carved": alleys_carved,
        "party_wall_shared": true,
        "settlement_layout": settlement_layout,
        "lynch_node_landmark": lynch_node_landmark,
        "sample_parcels": parcel_records.into_iter().take(12).collect::<Vec<_>>()
    })
}
