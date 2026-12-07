use super::{ArchPalette, j_bool, j_f32, j_i32, j_str, put, slab_for, stair_for, wall_for};
use crate::world::World;
use serde_json::{Value, json};

// ============================================================================
// Pillar 2A: Meso CGA Facade Compiler (Base-Shaft-Crown + 4..8 Block Relief)
// ============================================================================

/// Compute rhythmic bay widths summing exactly to `total_w` (eliminates monotonous uniform loops!)
fn partition_bays(total_w: i32, target_bay: i32, rhythm: &str) -> Vec<(i32, i32, &'static str)> {
    let min_bay = 5;
    let bay_w = target_bay.clamp(min_bay, 15);
    let count = ((total_w as f32 / bay_w as f32).round() as i32).max(1);
    let n = if matches!(rhythm, "aba" | "abcba" | "focal_center") && count >= 3 && count % 2 == 0 {
        count + 1
    } else {
        count
    };
    let n = n.min((total_w / min_bay).max(1));
    if n <= 1 {
        return vec![(0, total_w, "focal")];
    }

    // Assign relative weights & bay roles
    let mid = n / 2;
    let mut roles: Vec<&'static str> = Vec::with_capacity(n as usize);
    let mut weights: Vec<f32> = Vec::with_capacity(n as usize);
    for i in 0..n {
        let dist_mid = (i - mid).abs();
        let (role, wt) = match rhythm {
            "aba" => {
                if dist_mid == 0 {
                    ("focal", 1.38)
                } else if i == 0 || i == n - 1 {
                    ("end", 1.05)
                } else {
                    ("standard", 0.92)
                }
            }
            "alternating" => {
                if i % 2 == 0 {
                    ("accent", 1.18)
                } else {
                    ("standard", 0.86)
                }
            }
            "progressive" => {
                let t = 1.0 - (dist_mid as f32 / (mid.max(1) as f32));
                if dist_mid == 0 {
                    ("focal", 1.42)
                } else {
                    ("standard", 0.85 + t * 0.35)
                }
            }
            "focal_center" => {
                if dist_mid == 0 {
                    ("focal", 1.55)
                } else {
                    ("standard", 0.90)
                }
            }
            // "abcba" default
            _ => {
                if dist_mid == 0 {
                    ("focal", 1.45)
                } else if dist_mid == 1 {
                    ("accent", 1.12)
                } else if i == 0 || i == n - 1 {
                    ("end", 1.08)
                } else {
                    ("standard", 0.88)
                }
            }
        };
        roles.push(role);
        weights.push(wt);
    }

    let w_sum: f32 = weights.iter().sum();
    let mut widths: Vec<i32> = weights
        .iter()
        .map(|wt| ((total_w as f32 * (*wt / w_sum)).round() as i32).max(min_bay))
        .collect();

    // Adjust to exact sum == total_w
    let mut diff: i32 = total_w - widths.iter().sum::<i32>();
    let mut cursor = mid as usize;
    let mut guard = 0;
    while diff != 0 && guard < 200 {
        guard += 1;
        if diff > 0 {
            widths[cursor] += 1;
            diff -= 1;
        } else if widths[cursor] > min_bay {
            widths[cursor] -= 1;
            diff += 1;
        }
        cursor = (cursor + 1) % widths.len();
    }

    let mut out = Vec::with_capacity(widths.len());
    let mut off = 0;
    for (i, bw) in widths.into_iter().enumerate() {
        out.push((off, bw, roles[i]));
        off += bw;
    }
    out
}

/// Evaluate whether a point `(u_rel, v_rel)` inside a bay window opening `[0..span_u, 0..span_v]`
/// is inside the architectural arch void for the chosen arch vocabulary.
fn inside_arch_opening(u_rel: f32, v_rel: f32, span_u: f32, span_v: f32, arch_style: &str) -> bool {
    if span_u < 1.0 || span_v < 1.0 {
        return false;
    }
    let half = span_u * 0.5;
    let du = (u_rel - half).abs();
    if du > half {
        return false;
    }
    match arch_style {
        "pointed_gothic" | "gothic" => {
            let arch_h = (span_u * 0.72).min(span_v * 0.45);
            let spring = span_v - arch_h;
            if v_rel <= spring {
                true
            } else {
                let t = ((v_rel - spring) / arch_h.max(0.5)).clamp(0.0, 1.0);
                // Pointed lancet ogive curve
                let max_du = half * (1.0 - t * t).powf(0.75);
                du <= max_du
            }
        }
        "horseshoe" | "islamic" | "desert" => {
            let r = half * 1.12;
            let cy = span_v - r;
            if v_rel < cy - r * 0.28 {
                du <= half * 0.82
            } else {
                let dy = v_rel - cy;
                (du * du + dy * dy).sqrt() <= r
            }
        }
        "curved_modern" | "modern" => {
            let corner_r = (span_u * 0.18).min(2.0);
            if v_rel <= span_v - corner_r {
                true
            } else {
                let dx = (du - (half - corner_r)).max(0.0);
                let dy = (v_rel - (span_v - corner_r)).max(0.0);
                dx * dx + dy * dy <= corner_r * corner_r + 0.1
            }
        }
        "flat_lintel" | "chinese_dougong" | "japanese" => v_rel <= span_v,
        // "semicircular" default
        _ => {
            let r = half;
            let spring = (span_v - r).max(span_v * 0.5);
            if v_rel <= spring {
                true
            } else {
                let dy = v_rel - spring;
                let ry = (span_v - spring).max(0.5);
                (du / r.max(0.5)).powi(2) + (dy / ry).powi(2) <= 1.02
            }
        }
    }
}

/// Core Meso CGA Facade generator along an axis-aligned span!
/// `facing`: `"south"` (+Z outward), `"north"` (-Z outward), `"east"` (+X outward), `"west"` (-X outward).
/// `d = 0` is outermost relief plane; `d = relief_depth` is deepest inner backing plane.
pub fn build_cga_facade(world: &mut World, args: &Value) -> Value {
    let facing = j_str(args, "facing", "south").to_lowercase();
    let style = j_str(args, "style", "gothic");
    let mut pal = ArchPalette::for_style(style);
    pal.apply_overrides(args);

    let y0 = j_i32(args, "y0", j_i32(args, "y", 64));
    let height = j_i32(args, "height", j_i32(args, "h", 26)).clamp(10, 140);

    // Determine origin (ox, oz), tangent (tx, tz), inward normal (ix, iz), and wall width
    let (ox, oz, tx, tz, ix, iz, width) = if args.get("x0").is_some()
        && args.get("x1").is_some()
        && matches!(facing.as_str(), "north" | "south")
    {
        let a0 = j_i32(args, "x0", 0);
        let a1 = j_i32(args, "x1", 32);
        let z = j_i32(args, "z0", j_i32(args, "z", 0));
        let (xa, xb) = (a0.min(a1), a0.max(a1));
        let in_z = if facing == "south" { -1 } else { 1 };
        (xa, z, 1, 0, 0, in_z, (xb - xa + 1).max(7))
    } else if args.get("z0").is_some()
        && args.get("z1").is_some()
        && matches!(facing.as_str(), "east" | "west")
    {
        let b0 = j_i32(args, "z0", 0);
        let b1 = j_i32(args, "z1", 32);
        let x = j_i32(args, "x0", j_i32(args, "x", 0));
        let (za, zb) = (b0.min(b1), b0.max(b1));
        let in_x = if facing == "east" { -1 } else { 1 };
        (x, za, 0, 1, in_x, 0, (zb - za + 1).max(7))
    } else {
        let cx = j_i32(args, "cx", 0);
        let cz = j_i32(args, "cz", 0);
        let w = j_i32(args, "width", j_i32(args, "w", 35)).max(7);
        match facing.as_str() {
            "north" => (cx - w / 2, cz, 1, 0, 0, 1, w),
            "east" => (cx, cz - w / 2, 0, 1, -1, 0, w),
            "west" => (cx, cz - w / 2, 0, 1, 1, 0, w),
            _ => (cx - w / 2, cz, 1, 0, 0, -1, w),
        }
    };

    // Proportional Meso relief: scales automatically with facade width so wide buildings NEVER look flat!
    let auto_relief = if width >= 48 {
        6
    } else if width >= 30 {
        5
    } else if width >= 18 {
        4
    } else {
        3
    };
    let relief = j_i32(args, "relief_depth", auto_relief).clamp(2, 8);
    let default_bay = if width >= 44 {
        11
    } else if width >= 24 {
        9
    } else {
        7
    };
    let bay_w = j_i32(args, "bay_width", default_bay).clamp(5, 17);
    let rhythm = j_str(args, "bay_rhythm", "abcba").to_lowercase();
    let arch_style = j_str(
        args,
        "arch_style",
        match style {
            "gothic" | "fantasy" => "pointed_gothic",
            "desert" | "desert_byzantine" | "islamic" => "horseshoe",
            "chinese" | "tang_song" => "chinese_dougong",
            "modern" | "modern_brutalist" | "cyberpunk" => "curved_modern",
            _ => "semicircular",
        },
    )
    .to_lowercase();
    let glazing_density = j_f32(args, "glazing_density", 0.42).clamp(0.0, 0.85);
    let has_ground_portal = j_bool(args, "ground_portal", true);
    let miter_corners = j_bool(args, "miter_corners", false);

    // Base-Shaft-Crown Tripartite split
    let base_h = j_i32(
        args,
        "base_h",
        ((height as f32 * 0.24).round() as i32).clamp(5, 14),
    )
    .min(height - 6);
    let crown_h = j_i32(
        args,
        "crown_h",
        ((height as f32 * 0.16).round() as i32).clamp(4, 10),
    )
    .min(height - base_h - 3);
    let shaft_h = (height - base_h - crown_h).max(4);
    let floors = j_i32(args, "floors", (shaft_h / 7).max(1)).clamp(1, 10);
    let floor_step = (shaft_h as f32 / floors as f32).max(4.0);

    let bays = partition_bays(width, bay_w, &rhythm);
    let out_face = facing.as_str();
    let in_face = match out_face {
        "north" => "south",
        "south" => "north",
        "east" => "west",
        _ => "east",
    };

    let set_local = |world: &mut World, u: i32, vy: i32, depth: i32, spec: &str| {
        if miter_corners && depth > 0 {
            let corner_dist = u.min(width - 1 - u);
            if depth > corner_dist {
                return;
            }
        }
        let wx = ox + u * tx + depth * ix;
        let wz = oz + u * tz + depth * iz;
        put(world, wx, y0 + vy, wz, spec);
    };

    // 1. Continuous deep backing shell & horizontal Base/Shaft/Crown moldings
    let inner_wall_d = (relief - 1).max(2);
    let mid_wall_d = (relief / 2).max(1);
    for u in 0..width {
        for vy in 0..height {
            let is_base = vy < base_h;
            let is_crown = vy >= base_h + shaft_h;
            // Solid inner plane (will be carved by windows & portals below)
            let base_mat = if is_base {
                &pal.base_stone
            } else if is_crown {
                &pal.cornice
            } else if vy % 5 == 0 {
                &pal.wall_accent
            } else {
                &pal.wall
            };
            set_local(world, u, vy, inner_wall_d, base_mat);

            // Base battered plinth layers extending forward to d=0..mid
            if is_base {
                let d_start = if vy == 0 {
                    0
                } else if vy == 1 {
                    1.min(mid_wall_d)
                } else {
                    mid_wall_d
                };
                for d in d_start..inner_wall_d {
                    let mat = if vy == base_h - 1 {
                        &pal.trim
                    } else if vy <= 1 {
                        &pal.dark_stone
                    } else {
                        &pal.base_stone
                    };
                    set_local(world, u, vy, d, mat);
                }
                if vy == base_h - 1 {
                    // Crisp protruding water-table cornice between Base and Shaft
                    set_local(
                        world,
                        u,
                        vy,
                        (mid_wall_d - 1).max(0),
                        &stair_for(&pal.trim, in_face, "bottom"),
                    );
                }
            }

            // Crown deep cantilevered cornice / brackets / machicolation / dougong overhang!
            if is_crown {
                let cy = vy - (base_h + shaft_h);
                let overhang_out = if cy == crown_h - 1 {
                    -2
                } else if cy >= crown_h - 2 {
                    -1
                } else if cy >= 1 {
                    0
                } else {
                    1.min(mid_wall_d)
                };
                for d in overhang_out..=inner_wall_d {
                    if d == overhang_out && cy < crown_h - 1 {
                        // Bracket / corbel dentil rhythm
                        let is_corner_u = u == 0 || u == width - 1;
                        let is_corbel = is_corner_u
                            || match arch_style.as_str() {
                                "chinese_dougong" => (u % 3 == 0) || (cy >= crown_h - 2),
                                "pointed_gothic" => (u % 2 == 0) || (cy == crown_h - 2),
                                _ => (u % 3 != 1) || (cy >= crown_h - 2),
                            };
                        if is_corbel {
                            let bmat = if cy == 0 {
                                stair_for(&pal.trim, in_face, "top")
                            } else if cy == crown_h - 2 && arch_style == "chinese_dougong" {
                                pal.arch.clone()
                            } else {
                                pal.cornice.clone()
                            };
                            set_local(world, u, vy, d, &bmat);
                        }
                    } else if cy == crown_h - 1 {
                        // Top parapet / cornice cap
                        let is_merlon =
                            arch_style == "pointed_gothic" && (u % 2 == 1) && d == overhang_out;
                        if is_merlon {
                            set_local(world, u, vy, d, &slab_for(&pal.trim, "bottom"));
                        } else {
                            set_local(
                                world,
                                u,
                                vy,
                                d,
                                if d <= 0 { &pal.trim } else { &pal.cornice },
                            );
                        }
                    } else {
                        set_local(
                            world,
                            u,
                            vy,
                            d,
                            if d <= 0 { &pal.trim } else { &pal.wall_accent },
                        );
                    }
                }
            }
        }

        // Intermediate floor stringcourse moldings inside Shaft (including crisp projecting drip-mold slab at d=0!)
        for f in 1..floors {
            let fy = base_h + (f as f32 * floor_step).round() as i32;
            if fy < base_h + shaft_h - 1 {
                for d in (mid_wall_d - 1).max(0)..inner_wall_d {
                    set_local(world, u, fy, d, &pal.trim);
                }
                set_local(
                    world,
                    u,
                    fy,
                    (mid_wall_d - 1).max(0),
                    &slab_for(&pal.trim, "top"),
                );
                if u == 0 || u == width - 1 || u % 2 == 0 {
                    set_local(world, u, fy, 0, &slab_for(&pal.trim, "top"));
                }
            }
        }
    }

    // 2. Sculpt Giant-Order Pilasters/Buttresses & Deep Recessed Arched Bays
    let mut bay_reports: Vec<Value> = Vec::new();
    for (bi, &(u_start, bw, role)) in bays.iter().enumerate() {
        let u_end = u_start + bw - 1;
        let is_focal = role == "focal";
        let pier_w = if bw >= 8 && (is_focal || bi == 0 || bi == bays.len() - 1) {
            2
        } else {
            1
        };

        // Projecting Giant-Order Pilasters / Buttresses at bay boundaries (full height, d=0..inner_wall_d)
        for &pier_side in &[0, 1] {
            let pu0 = if pier_side == 0 {
                u_start
            } else {
                (u_end - pier_w + 1).max(u_start)
            };
            let pu1 = if pier_side == 0 {
                (u_start + pier_w - 1).min(u_end)
            } else {
                u_end
            };
            let is_outer_corner =
                (bi == 0 && pier_side == 0) || (bi == bays.len() - 1 && pier_side == 1);
            let outer_d = if is_outer_corner || is_focal {
                0
            } else {
                1.min(mid_wall_d)
            };
            for pu in pu0..=pu1 {
                for vy in 0..(base_h + shaft_h) {
                    let d_cur = if vy < base_h {
                        (outer_d - 1).max(0)
                    } else {
                        outer_d
                    };
                    for d in d_cur..inner_wall_d {
                        let mat = if vy < base_h {
                            &pal.dark_stone
                        } else if vy == base_h
                            || vy == base_h + shaft_h - 1
                            || (is_outer_corner && (vy % 2 == 0))
                        {
                            &pal.trim
                        } else {
                            &pal.pillar
                        };
                        set_local(world, pu, vy, d, mat);
                    }
                    // Decorative pilaster capital & stepped buttress shoulder
                    if vy == base_h + shaft_h - 2 && d_cur > 0 {
                        set_local(
                            world,
                            pu,
                            vy,
                            d_cur - 1,
                            &stair_for(&pal.trim, in_face, "top"),
                        );
                    }
                }
            }
        }

        // Carve Ground-Level Base Archway / Focal Portal (Human Scale Anchor!)
        let open_u0 = u_start + pier_w;
        let open_u1 = u_end - pier_w;
        let open_w = (open_u1 - open_u0 + 1).max(1);
        // Clear outer relief pocket `0..mid_wall_d` inside each shaft bay so perpendicular facades'
        // corner piers never brick over this facade's recessed window bays!
        if open_w >= 2 && mid_wall_d >= 1 {
            for u in open_u0..=open_u1 {
                for vy in base_h..(base_h + shaft_h) {
                    for d in 0..mid_wall_d {
                        set_local(world, u, vy, d, "air");
                    }
                }
            }
        }
        if open_w >= 3 && base_h >= 5 {
            let portal_h = (base_h - 1).min(if is_focal { 7 } else { 5 });
            let portal_y0 = 1;
            for u in open_u0..=open_u1 {
                let u_rel = (u - open_u0) as f32 + 0.5;
                for vy in portal_y0..(portal_y0 + portal_h) {
                    let v_rel = (vy - portal_y0) as f32 + 0.5;
                    let inside = inside_arch_opening(
                        u_rel,
                        v_rel,
                        open_w as f32,
                        portal_h as f32,
                        &arch_style,
                    );
                    if inside {
                        if is_focal && has_ground_portal {
                            // Deep shadowed monumental entry portal (walkable!)
                            for d in 0..=inner_wall_d {
                                set_local(world, u, vy, d, "air");
                            }
                        } else {
                            // Recessed blind arcade / shop alcove on non-focal base bays
                            for d in 0..inner_wall_d {
                                set_local(world, u, vy, d, "air");
                            }
                            if vy > portal_y0
                                && vy <= portal_y0 + portal_h - 2
                                && glazing_density > 0.15
                            {
                                set_local(world, u, vy, inner_wall_d, &pal.glass);
                            }
                        }
                    } else if vy >= portal_y0 + portal_h / 2 {
                        // Carved stone archivolt surround at mid plane
                        set_local(world, u, vy, mid_wall_d, &pal.arch);
                    }
                }
            }
            // Human-scale entry steps + flanking warm lanterns at focal portal
            if is_focal && has_ground_portal {
                for u in open_u0..=open_u1 {
                    set_local(world, u, 0, 0, &stair_for(&pal.trim, in_face, "bottom"));
                    set_local(world, u, 0, -1, &slab_for(&pal.base_stone, "bottom"));
                }
                set_local(world, open_u0 - 1, 3.min(base_h - 1), 0, &pal.light);
                set_local(world, open_u1 + 1, 3.min(base_h - 1), 0, &pal.light);
            }
        }

        // Carve Multi-Floor Meso Compound Windows & Tracery inside Shaft!
        if open_w >= 3 && glazing_density > 0.05 {
            for f in 0..floors {
                let fy0 = base_h + (f as f32 * floor_step).round() as i32 + 1;
                let fy1 = (base_h + ((f + 1) as f32 * floor_step).round() as i32 - 2)
                    .min(base_h + shaft_h - 2);
                let win_h = fy1 - fy0 + 1;
                if win_h < 3 {
                    continue;
                }
                // Narrower window on standard bays, grand tall compound window on focal/accent bays
                let pad_u = if is_focal || role == "accent" || open_w <= 4 {
                    0
                } else {
                    1
                };
                let wu0 = open_u0 + pad_u;
                let wu1 = open_u1 - pad_u;
                let win_w = wu1 - wu0 + 1;
                if win_w < 2 {
                    continue;
                }

                // Sill / Balcony with human-scale railing anchor at floor ledge!
                for u in (wu0 - 1).max(u_start)..=(wu1 + 1).min(u_end) {
                    set_local(world, u, fy0 - 1, mid_wall_d, &pal.trim);
                    if is_focal && f == 0 && mid_wall_d >= 1 {
                        set_local(
                            world,
                            u,
                            fy0 - 1,
                            mid_wall_d - 1,
                            &slab_for(&pal.trim, "top"),
                        );
                        set_local(world, u, fy0, mid_wall_d - 1, &wall_for(&pal.trim));
                    }
                }

                let mid_u = (wu0 + wu1) / 2;
                let has_mullion = win_w >= 5;
                let has_transom = win_h >= 6;
                let transom_y = fy0 + (win_h * 55) / 100;

                for u in wu0..=wu1 {
                    let u_rel = (u - wu0) as f32 + 0.5;
                    for vy in fy0..=fy1 {
                        let v_rel = (vy - fy0) as f32 + 0.5;
                        let inside = inside_arch_opening(
                            u_rel,
                            v_rel,
                            win_w as f32,
                            win_h as f32,
                            &arch_style,
                        );
                        if inside {
                            // Deep shadow recess from outer relief face to inner_wall_d - 1
                            for d in 0..inner_wall_d {
                                set_local(world, u, vy, d, "air");
                            }
                            // Central stone mullion / transom / rose oculus tracery at inner_wall_d - 1
                            let is_mullion = has_mullion && u == mid_u && vy < transom_y;
                            let is_transom = has_transom && vy == transom_y;
                            let is_rose_center = is_focal
                                && win_w >= 5
                                && win_h >= 5
                                && vy > transom_y
                                && (u - mid_u).abs() <= 1
                                && (vy - (transom_y + (fy1 - transom_y) / 2)).abs() <= 1
                                && ((u - mid_u).abs()
                                    + (vy - (transom_y + (fy1 - transom_y) / 2)).abs()
                                    == 1);

                            if is_mullion || is_transom || is_rose_center {
                                set_local(
                                    world,
                                    u,
                                    vy,
                                    (inner_wall_d - 1).max(mid_wall_d),
                                    &wall_for(&pal.trim),
                                );
                            }
                            set_local(world, u, vy, inner_wall_d, &pal.glass);
                        } else if vy >= fy0 + win_h / 2 {
                            // Carved arch spandrel framing the top of the window
                            set_local(world, u, vy, mid_wall_d, &pal.arch);
                        }
                    }
                }
            }
        }

        bay_reports.push(json!({
            "index": bi,
            "u_start": u_start,
            "width": bw,
            "role": role
        }));
    }

    json!({
        "kind": "cga_facade",
        "facing": out_face,
        "width": width,
        "height": height,
        "relief_depth": relief,
        "relief_to_width_pct": ((relief as f32 / width as f32) * 1000.0).round() / 10.0,
        "tripartite": { "base_h": base_h, "shaft_h": shaft_h, "crown_h": crown_h, "floors": floors },
        "arch_style": arch_style,
        "bay_rhythm": rhythm,
        "bays": bay_reports
    })
}
