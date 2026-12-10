use super::trees::*;
use super::*;

/// Master Custom Botanical Tree Generator (replaces legacy lollipop `build_tree`).
/// Supports `kind="tree" | "custom_tree" | "botanical_tree"` with `species` (or `tree_type` / `style` / `kind`).
pub fn build_custom_tree_with_report(world: &mut World, args: &Value) -> Value {
    let cx = j_i32(args, "x", j_i32(args, "cx", 0));
    let cz = j_i32(args, "z", j_i32(args, "cz", 0));
    let y0 = resolve_y(world, args, "y", cx, cz, 65);

    // Resolve species gracefully: `species` > `tree_type` > `style` > `kind` (if not generic "tree"/"custom_tree")
    let raw_sp = args
        .get("species")
        .or_else(|| args.get("tree_type"))
        .or_else(|| args.get("style"))
        .and_then(|v| v.as_str())
        .unwrap_or_else(|| {
            let k = j_str(args, "kind", "oak");
            if matches!(
                k.to_lowercase().as_str(),
                "tree" | "custom_tree" | "botanical_tree"
            ) {
                "oak"
            } else {
                k
            }
        });
    let species = normalize_tree_species(raw_sp);
    let seed = args
        .get("seed")
        .and_then(|v| v.as_u64())
        .map(|s| s as u32)
        .unwrap_or_else(|| {
            ((cx.wrapping_mul(73856093))
                ^ (cz.wrapping_mul(19349663))
                ^ (y0.wrapping_mul(83492791))) as u32
        });

    let def_h = match species {
        "alpine_spruce" => 15,
        "ginkgo" => 14,
        "bonsai_pine" => 10,
        "willow" => 11,
        "cherry" => 10,
        "maple" => 10,
        "palm" => 11,
        "cypress" => 12,
        "bamboo_grove" => 10,
        "dead_tree" => 10,
        _ => 12,
    };
    let h = j_i32(args, "h", j_i32(args, "height", def_h)).clamp(5, 36);
    let snow_cap = j_bool(args, "snow_cap", false);
    let leaf_litter = j_bool(args, "leaf_litter", true);

    if species == "bamboo_grove" {
        let rad = j_i32(args, "radius", (h / 3).clamp(3, 6));
        return build_bamboo_grove(world, cx, y0, cz, h, rad, seed);
    }

    let pal = build_tree_palette(world, species, args);
    let mut wood_cells: HashSet<(i32, i32, i32)> = HashSet::new();
    let mut wood_blocks = 0usize;
    let mut leaf_blocks = 0usize;
    let mut drip_bounds = [i32::MAX, i32::MIN, i32::MAX, i32::MIN];

    // Lean vector (user can pass explicit `lean_angle` / `lean_x` / `lean_z` or deterministic organic lean)
    let rand_ang = hash2(cx, cz, seed.wrapping_add(11)) * 2.0 * PI;
    let lean_ang = args
        .get("lean_angle")
        .and_then(|v| v.as_f64())
        .map(|deg| (deg as f32).to_radians())
        .unwrap_or(rand_ang);
    let def_lean = match species {
        "bonsai_pine" => 0.42,
        "palm" => 0.48,
        "willow" => 0.28,
        "cherry" | "maple" => 0.22,
        "dead_tree" => 0.30,
        "cypress" | "alpine_spruce" => 0.04,
        _ => 0.14,
    };
    let lean_amt = j_f32(args, "lean", def_lean).clamp(0.0, 0.9);
    let ldx = j_f32(args, "lean_x", lean_ang.cos() * lean_amt * h as f32);
    let ldz = j_f32(args, "lean_z", lean_ang.sin() * lean_amt * h as f32);

    // 1) Scale-proportional Flared Buttress Roots (tight compact flare on small trees, majestic roots on large trees!)
    let base_r = if h >= 16 {
        1.45
    } else if h >= 11 {
        1.05
    } else if h >= 8 {
        0.72
    } else {
        0.55
    };
    ground_onto_terrain(world, cx, y0, cz, pal.wood, 8);
    let root_count: usize = match species {
        "cypress" => 2,
        "birch" | "palm" => {
            if h <= 8 {
                2
            } else {
                3
            }
        }
        "mangrove" => 6,
        _ => {
            if h >= 12 {
                5
            } else if h >= 9 {
                3
            } else {
                2
            }
        }
    };
    for ri in 0..root_count {
        let ang = (ri as f32 / root_count as f32) * 2.0 * PI
            + hash2(cx + ri as i32, cz, seed.wrapping_add(29)) * 0.55;
        let reach = if species == "mangrove" {
            (h as f32 * 0.25 + hash2(ri as i32, cz, seed.wrapping_add(41)) * 1.4).clamp(2.2, 4.4)
        } else if h <= 8 {
            (0.9 + hash2(ri as i32, cz, seed.wrapping_add(41)) * 0.45).min(1.4)
        } else if h <= 13 {
            (base_r + 0.45 + hash2(ri as i32, cz, seed.wrapping_add(41)) * 0.65).min(2.1)
        } else {
            (base_r + 0.8 + hash2(ri as i32, cz, seed.wrapping_add(41)) * 0.9).min(3.1)
        };
        let rx = cx as f32 + ang.cos() * reach;
        let rz = cz as f32 + ang.sin() * reach;
        let start_y = if species == "mangrove" {
            y0 as f32 + (h as f32 * 0.28).clamp(1.8, 3.2)
        } else if h <= 9 {
            y0 as f32 + 0.7
        } else {
            y0 as f32 + 1.15
        };
        let p0 = Vec3::new(cx as f32, start_y, cz as f32);
        let pc = Vec3::new(
            cx as f32 + ang.cos() * reach * 0.50,
            y0 as f32 + 0.4,
            cz as f32 + ang.sin() * reach * 0.50,
        );
        let p1 = Vec3::new(rx, (y0 - 1) as f32, rz);
        wood_blocks += draw_wood_curve(
            world,
            WoodCurve {
                p0,
                pc,
                p1,
                r0: (base_r * 0.50).max(0.45),
                r1: 0.44,
            },
            pal.wood,
            pal.wood,
            &mut wood_cells,
        );
        let irx = rx.round() as i32;
        let irz = rz.round() as i32;
        ground_onto_terrain(world, irx, y0 - 1, irz, pal.wood, 7);
        // Subtle root-collar moss pad & mossy soil integration
        if hash2(irx, irz, seed.wrapping_add(83)) < 0.55 {
            if world.get_id(irx, y0 - 1, irz) != 0 && hash2(irx, irz, seed.wrapping_add(91)) < 0.45
            {
                world.set_id(irx, y0 - 1, irz, pal.moss_block);
            }
            if world.get_id(irx, y0, irz) == 0 {
                world.set_id(irx, y0, irz, pal.moss_carpet);
            }
        }
    }

    // 2) Species-Specific Skeleton Trunk, Boughs, Twigs & Sculpted Canopy Pads!
    match species {
        "bonsai_pine" => {
            // Sinuous S-curved Oriental Ancient Pine (迎客松) with cantilevered horizontal cloud pads!
            let p0 = Vec3::new(cx as f32, y0 as f32, cz as f32);
            let pc = Vec3::new(
                cx as f32 + ldx * 0.15 - ldz * 0.28,
                y0 as f32 + h as f32 * 0.55,
                cz as f32 + ldz * 0.15 + ldx * 0.28,
            );
            let p1 = Vec3::new(
                cx as f32 + ldx,
                y0 as f32 + h as f32 * 0.92,
                cz as f32 + ldz,
            );
            wood_blocks += draw_wood_curve(
                world,
                WoodCurve {
                    p0,
                    pc,
                    p1,
                    r0: base_r.max(0.95),
                    r1: 0.55,
                },
                pal.wood,
                pal.twig,
                &mut wood_cells,
            );

            let pad_tiers = if h >= 12 { 5 } else { 4 };
            for ti in 0..pad_tiers {
                let frac = 0.44 + (ti as f32 / (pad_tiers - 1).max(1) as f32) * 0.54;
                let b_start = Vec3::quad_bezier(p0, pc, p1, frac);
                // Dramatic reaching lower welcoming bough on tier 0, alternating horizontal cloud pads upward!
                let side_ang = lean_ang
                    + match ti {
                        0 => 0.25,
                        1 => -1.55,
                        2 => 1.75,
                        3 => -0.65,
                        _ => 0.1,
                    }
                    + (hash2(ti, cx, seed.wrapping_add(149)) - 0.5) * 0.45;
                let reach = if ti == 0 {
                    (h as f32 * 0.58).clamp(3.8, 8.5)
                } else if ti == pad_tiers - 1 {
                    (h as f32 * 0.22).clamp(1.6, 3.8)
                } else {
                    (h as f32 * (0.48 - frac * 0.18)).clamp(2.8, 6.8)
                };
                let b_end = Vec3::new(
                    b_start.x + side_ang.cos() * reach,
                    b_start.y + if ti == 0 { -0.4 } else { 0.8 + frac * 0.9 },
                    b_start.z + side_ang.sin() * reach,
                );
                let b_ctrl = Vec3::new(
                    lerp(b_start.x, b_end.x, 0.55),
                    b_start.y + 0.9,
                    lerp(b_start.z, b_end.z, 0.55),
                );
                wood_blocks += draw_wood_curve(
                    world,
                    WoodCurve {
                        p0: b_start,
                        pc: b_ctrl,
                        p1: b_end,
                        r0: 0.62,
                        r1: 0.42,
                    },
                    pal.wood,
                    pal.twig,
                    &mut wood_cells,
                );

                // Wide, crisp, flat-bottomed pine needle cloud pad sitting cleanly atop the bough tip!
                let prx = (reach * 0.62).clamp(2.4, 4.8);
                let pry = (prx * 0.42).clamp(1.3, 2.2);
                let prz =
                    (prx * (0.78 + hash2(ti, cz, seed.wrapping_add(211)) * 0.35)).clamp(2.2, 4.6);
                leaf_blocks += place_foliage_pad(
                    world,
                    FoliagePadSpec {
                        center: [b_end.x, b_end.y + 0.9, b_end.z],
                        radii: [prx, pry, prz],
                        porosity: 0.18,
                        flat_underside: true,
                        snow_cap,
                        seed: seed.wrapping_add(ti as u32 * 73),
                    },
                    &pal,
                    &wood_cells,
                    &mut drip_bounds,
                );
                // Secondary offset sub-cloud for natural asymmetric bonsai layering
                if ti < pad_tiers - 1 {
                    let s_ang = side_ang + 0.85;
                    leaf_blocks += place_foliage_pad(
                        world,
                        FoliagePadSpec {
                            center: [
                                b_end.x + s_ang.cos() * (prx * 0.48),
                                b_end.y + 1.3,
                                b_end.z + s_ang.sin() * (prx * 0.48),
                            ],
                            radii: [prx * 0.65, pry * 0.82, prz * 0.65],
                            porosity: 0.22,
                            flat_underside: true,
                            snow_cap,
                            seed: seed.wrapping_add(ti as u32 * 131 + 17),
                        },
                        &pal,
                        &wood_cells,
                        &mut drip_bounds,
                    );
                }
            }
            // Crown summit cloud cap
            leaf_blocks += place_foliage_pad(
                world,
                FoliagePadSpec {
                    center: [p1.x, p1.y + 1.2, p1.z],
                    radii: [
                        (h as f32 * 0.30).clamp(2.4, 4.4),
                        1.6,
                        (h as f32 * 0.28).clamp(2.2, 4.2),
                    ],
                    porosity: 0.18,
                    flat_underside: true,
                    snow_cap,
                    seed: seed.wrapping_add(509),
                },
                &pal,
                &wood_cells,
                &mut drip_bounds,
            );
        }

        "willow" => {
            // Waterfront Weeping Willow (垂柳): leaning curved trunk + arching boughs + cascading leaf curtains!
            let p0 = Vec3::new(cx as f32, y0 as f32, cz as f32);
            let pc = Vec3::new(
                cx as f32 + ldx * 0.45,
                y0 as f32 + h as f32 * 0.52,
                cz as f32 + ldz * 0.45,
            );
            let p1 = Vec3::new(
                cx as f32 + ldx,
                y0 as f32 + h as f32 * 0.78,
                cz as f32 + ldz,
            );
            wood_blocks += draw_wood_curve(
                world,
                WoodCurve {
                    p0,
                    pc,
                    p1,
                    r0: base_r.max(1.0),
                    r1: 0.62,
                },
                pal.wood,
                pal.twig,
                &mut wood_cells,
            );

            let limbs = 7;
            let mut curtain_anchors: Vec<(i32, i32, i32)> = Vec::new();
            for li in 0..limbs {
                let ang = (li as f32 / limbs as f32) * 2.0 * PI
                    + hash2(li, cx, seed.wrapping_add(61)) * 0.45;
                let reach = (h as f32 * (0.42 + hash2(li, cz, seed.wrapping_add(97)) * 0.20))
                    .clamp(3.2, 6.8);
                let b0 = Vec3::quad_bezier(p0, pc, p1, 0.72 + (li % 3) as f32 * 0.11);
                let bc = Vec3::new(
                    b0.x + ang.cos() * reach * 0.55,
                    b0.y + 2.4,
                    b0.z + ang.sin() * reach * 0.55,
                );
                let b1 = Vec3::new(
                    b0.x + ang.cos() * reach,
                    b0.y + 0.6,
                    b0.z + ang.sin() * reach,
                );
                wood_blocks += draw_wood_curve(
                    world,
                    WoodCurve {
                        p0: b0,
                        pc: bc,
                        p1: b1,
                        r0: 0.58,
                        r1: 0.42,
                    },
                    pal.wood,
                    pal.twig,
                    &mut wood_cells,
                );
                leaf_blocks += place_foliage_pad(
                    world,
                    FoliagePadSpec {
                        center: [bc.x, bc.y + 0.4, bc.z],
                        radii: [2.6, 1.8, 2.6],
                        porosity: 0.22,
                        flat_underside: false,
                        snow_cap,
                        seed: seed.wrapping_add(li as u32 * 53),
                    },
                    &pal,
                    &wood_cells,
                    &mut drip_bounds,
                );
                leaf_blocks += place_foliage_pad(
                    world,
                    FoliagePadSpec {
                        center: [b1.x, b1.y + 0.3, b1.z],
                        radii: [2.3, 1.5, 2.3],
                        porosity: 0.20,
                        flat_underside: false,
                        snow_cap,
                        seed: seed.wrapping_add(li as u32 * 89 + 7),
                    },
                    &pal,
                    &wood_cells,
                    &mut drip_bounds,
                );
                // Sample weeping curtain drop points along outer rim of each arch limb
                for k in 0..5 {
                    let ca = ang + (k as f32 - 2.0) * 0.38;
                    let cr = reach * (0.72 + (k % 2) as f32 * 0.28);
                    curtain_anchors.push((
                        (b0.x + ca.cos() * cr).round() as i32,
                        (b1.y + 0.4).round() as i32,
                        (b0.z + ca.sin() * cr).round() as i32,
                    ));
                }
            }
            // Top umbrella dome
            leaf_blocks += place_foliage_pad(
                world,
                FoliagePadSpec {
                    center: [p1.x, p1.y + 2.0, p1.z],
                    radii: [
                        (h as f32 * 0.34).clamp(2.8, 4.6),
                        2.0,
                        (h as f32 * 0.34).clamp(2.8, 4.6),
                    ],
                    porosity: 0.20,
                    flat_underside: false,
                    snow_cap,
                    seed: seed.wrapping_add(701),
                },
                &pal,
                &wood_cells,
                &mut drip_bounds,
            );
            // Cascading weeping willow curtains (ALWAYS anchored directly beneath real canopy foliage — ZERO floating strands!)
            for (idx, (ax, ay, az)) in curtain_anchors.into_iter().enumerate() {
                let mut anchor_top = None;
                for probe in (ay.saturating_sub(1)..=(ay + 4).min(world.max_y_limit)).rev() {
                    if world.get_id(ax, probe, az) != 0 && world.get_id(ax, probe - 1, az) == 0 {
                        anchor_top = Some(probe - 1);
                        break;
                    }
                }
                let Some(start_y) = anchor_top else {
                    continue;
                };
                let drop_len = 3
                    + (hash2(ax + idx as i32, az, seed.wrapping_add(313)) * (h as f32 * 0.45))
                        as i32;
                let drop_len = drop_len.clamp(3, 8);
                for dy in 0..drop_len {
                    let wy = start_y - dy;
                    if wy <= y0 + 1 || wy < world.min_y_limit {
                        break;
                    }
                    // Stop cleanly before colliding with solid ground/roofs/water
                    if world.get_id(ax, wy - 1, az) != 0 && dy >= 2 {
                        break;
                    }
                    if world.get_id(ax, wy, az) == 0 {
                        let blk = if dy % 2 == 0 {
                            pal.hanging_a
                        } else {
                            pal.hanging_b
                        };
                        world.set_id(ax, wy, az, blk);
                        leaf_blocks += 1;
                    }
                }
            }
        }

        "alpine_spruce" => {
            // Tiered Nordic/Alpine Conifer with genuine radial downward-drooping bough whorls!
            let p0 = Vec3::new(cx as f32, y0 as f32, cz as f32);
            let pc = Vec3::new(
                cx as f32 + ldx * 0.5,
                y0 as f32 + h as f32 * 0.5,
                cz as f32 + ldz * 0.5,
            );
            let p1 = Vec3::new(cx as f32 + ldx, y0 as f32 + h as f32, cz as f32 + ldz);
            wood_blocks += draw_wood_curve(
                world,
                WoodCurve {
                    p0,
                    pc,
                    p1,
                    r0: base_r.max(0.85),
                    r1: 0.45,
                },
                pal.wood,
                pal.twig,
                &mut wood_cells,
            );

            let start_dy = (h / 5).clamp(2, 3);
            let mut y = y0 + start_dy;
            let mut tier = 0u32;
            while y < y0 + h - 1 {
                let t = (y - (y0 + start_dy)) as f32 / (h - start_dy).max(1) as f32;
                let max_r = ((1.0 - t * 0.76) * (h as f32 * 0.42).max(3.6)).clamp(1.4, 6.2);
                let arms = if max_r >= 3.2 {
                    6
                } else if max_r >= 2.0 {
                    5
                } else {
                    4
                };
                let rot_off = tier as f32 * 0.67;
                let center = Vec3::quad_bezier(p0, pc, p1, (y - y0) as f32 / h.max(1) as f32);
                let ccx = center.x.round() as i32;
                let ccz = center.z.round() as i32;
                // Lush inner needle collar around trunk at every tier so small/medium spruces never look bare!
                for (dx, dz) in [
                    (1i32, 0i32),
                    (-1, 0),
                    (0, 1),
                    (0, -1),
                    (1, 1),
                    (-1, 1),
                    (1, -1),
                    (-1, -1),
                ] {
                    if (dx.abs() + dz.abs() == 2) && max_r < 2.2 {
                        continue;
                    }
                    for dy2 in 0..=1 {
                        let (nx, ny, nz) = (ccx + dx, y + dy2, ccz + dz);
                        if ny <= world.max_y_limit
                            && !wood_cells.contains(&(nx, ny, nz))
                            && world.get_id(nx, ny, nz) == 0
                        {
                            world.set_id(
                                nx,
                                ny,
                                nz,
                                if dy2 > 0 { pal.leaf_main } else { pal.leaf_alt },
                            );
                            leaf_blocks += 1;
                            drip_bounds[0] = drip_bounds[0].min(nx);
                            drip_bounds[1] = drip_bounds[1].max(nx);
                            drip_bounds[2] = drip_bounds[2].min(nz);
                            drip_bounds[3] = drip_bounds[3].max(nz);
                        }
                    }
                }

                for ai in 0..arms {
                    let ang = rot_off
                        + (ai as f32 / arms as f32) * 2.0 * PI
                        + (hash2(ai, tier as i32, seed.wrapping_add(173)) - 0.5) * 0.32;
                    let arm_len =
                        max_r * (0.78 + hash2(tier as i32, ai, seed.wrapping_add(239)) * 0.34);
                    let steps = arm_len.ceil() as i32;
                    for s in 1..=steps {
                        let f = s as f32 / steps.max(1) as f32;
                        let droop = (f * f * 1.45).round() as i32;
                        let wx = (center.x + ang.cos() * arm_len * f).round() as i32;
                        let wz = (center.z + ang.sin() * arm_len * f).round() as i32;
                        let wy = y - droop;
                        if wy < y0 + 1 || wy > world.max_y_limit {
                            continue;
                        }
                        // Inner timber rib on wide lower tiers
                        if f < 0.45 && max_r >= 3.0 {
                            world.set_id(wx, wy, wz, pal.wood);
                            wood_cells.insert((wx, wy, wz));
                            wood_blocks += 1;
                        }
                        // Needles around each drooping bough arm
                        for (dx, dy2, dz) in [
                            (0, 0, 0),
                            (0, 1, 0),
                            (1, 0, 0),
                            (-1, 0, 0),
                            (0, 0, 1),
                            (0, 0, -1),
                        ] {
                            if f > 0.78
                                && (dx != 0 || dz != 0)
                                && hash3(wx + dx, wy + dy2, wz + dz, seed) < 0.55
                            {
                                continue;
                            }
                            let nx = wx + dx;
                            let ny = wy + dy2;
                            let nz = wz + dz;
                            if !wood_cells.contains(&(nx, ny, nz)) && world.get_id(nx, ny, nz) == 0
                            {
                                let blk = if dy2 > 0 { pal.leaf_main } else { pal.leaf_alt };
                                world.set_id(nx, ny, nz, blk);
                                leaf_blocks += 1;
                                drip_bounds[0] = drip_bounds[0].min(nx);
                                drip_bounds[1] = drip_bounds[1].max(nx);
                                drip_bounds[2] = drip_bounds[2].min(nz);
                                drip_bounds[3] = drip_bounds[3].max(nz);
                                if snow_cap
                                    && dy2 > 0
                                    && world.get_id(nx, ny + 1, nz) == 0
                                    && hash2(nx, nz, seed) < 0.65
                                {
                                    world.set_id(nx, ny + 1, nz, pal.snow);
                                }
                            }
                        }
                    }
                }
                y += 2;
                tier += 1;
            }
            // Crisp tapered Alpine spire tip (cross collar -> needle point!)
            let tip_x = p1.x.round() as i32;
            let tip_z = p1.z.round() as i32;
            let tip_y = p1.y.round() as i32;
            for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1), (0, 0)] {
                if tip_y <= world.max_y_limit && world.get_id(tip_x + dx, tip_y, tip_z + dz) == 0 {
                    world.set_id(tip_x + dx, tip_y, tip_z + dz, pal.leaf_main);
                    leaf_blocks += 1;
                }
            }
            for dy in 1..=2 {
                let ty = (tip_y + dy).min(world.max_y_limit);
                world.set_id(tip_x, ty, tip_z, pal.leaf_main);
                leaf_blocks += 1;
            }
        }

        "palm" => {
            // Sweeping Coastal Palm with 7 parabolic ribbed fronds & coconuts (scaled cleanly to h)!
            let p0 = Vec3::new(cx as f32, y0 as f32, cz as f32);
            let pc = Vec3::new(
                cx as f32 + ldx * 0.25,
                y0 as f32 + h as f32 * 0.62,
                cz as f32 + ldz * 0.25,
            );
            let p1 = Vec3::new(cx as f32 + ldx, y0 as f32 + h as f32, cz as f32 + ldz);
            wood_blocks += draw_wood_curve(
                world,
                WoodCurve {
                    p0,
                    pc,
                    p1,
                    r0: 0.72,
                    r1: 0.48,
                },
                pal.wood,
                pal.wood,
                &mut wood_cells,
            );

            let top_x = p1.x.round() as i32;
            let top_y = p1.y.round() as i32;
            let top_z = p1.z.round() as i32;
            // Crown heart leaves + coconuts tucked cleanly under crown
            if top_y < world.max_y_limit {
                world.set_id(top_x, top_y + 1, top_z, pal.leaf_main);
                leaf_blocks += 1;
            }
            let coco = world.palette.get_or_insert("brown_terracotta");
            for (dx, dz) in [(1, 0), (-1, 0), (0, 1)] {
                if world.get_id(top_x + dx, top_y - 1, top_z + dz) == 0 {
                    world.set_id(top_x + dx, top_y - 1, top_z + dz, coco);
                }
            }
            let fronds = 5;
            for fi in 0..fronds {
                let ang = (fi as f32 / fronds as f32) * 2.0 * PI
                    + hash2(fi, cx, seed.wrapping_add(41)) * 0.30;
                let flen = (h as f32 * 0.55).clamp(3.8, 7.2);
                let steps = (flen * 2.5).ceil() as i32;
                let px_dir = -ang.sin();
                let pz_dir = ang.cos();
                let mut prev_pt: Option<(i32, i32, i32)> = Some((top_x, top_y, top_z));
                for s in 1..=steps {
                    let f = s as f32 / steps as f32;
                    let arc_y = (f * PI * 0.68).sin() * (flen * 0.42).clamp(1.6, 2.6)
                        - f * f * (flen * 0.52).clamp(1.9, 3.2);
                    let fx = p1.x + ang.cos() * flen * f;
                    let fy = p1.y + 0.6 + arc_y;
                    let fz = p1.z + ang.sin() * flen * f;
                    let ix = fx.round() as i32;
                    let iy = fy.round() as i32;
                    let iz = fz.round() as i32;
                    if iy >= world.min_y_limit && iy <= world.max_y_limit {
                        // Keep midrib 6-connected with lush palm foliage (no floating wood slabs!)
                        if let Some((px, py, pz)) = prev_pt {
                            let (mut cx_s, mut cy_s, mut cz_s) = (px, py, pz);
                            while cx_s != ix || cy_s != iy || cz_s != iz {
                                if cx_s != ix {
                                    cx_s += (ix - cx_s).signum();
                                } else if cz_s != iz {
                                    cz_s += (iz - cz_s).signum();
                                } else if cy_s != iy {
                                    cy_s += (iy - cy_s).signum();
                                }
                                if cy_s >= world.min_y_limit
                                    && cy_s <= world.max_y_limit
                                    && world.get_id(cx_s, cy_s, cz_s) == 0
                                {
                                    world.set_id(cx_s, cy_s, cz_s, pal.leaf_main);
                                    leaf_blocks += 1;
                                }
                            }
                        }
                        prev_pt = Some((ix, iy, iz));
                        world.set_id(ix, iy, iz, pal.leaf_main);
                        leaf_blocks += 1;
                        drip_bounds[0] = drip_bounds[0].min(ix);
                        drip_bounds[1] = drip_bounds[1].max(ix);
                        drip_bounds[2] = drip_bounds[2].min(iz);
                        drip_bounds[3] = drip_bounds[3].max(iz);
                        // Frond leaflets on both sides of the midrib
                        if f > 0.16 && f < 0.88 {
                            for side in [-1.0f32, 1.0] {
                                let lx = (fx + px_dir * side).round() as i32;
                                let lz = (fz + pz_dir * side).round() as i32;
                                if world.get_id(lx, iy, lz) == 0 {
                                    world.set_id(lx, iy, lz, pal.leaf_alt);
                                    leaf_blocks += 1;
                                }
                            }
                        }
                    }
                }
            }
        }

        "cypress" => {
            // Mediterranean Sculpted Pencil Cypress (graceful flame-tapered silhouette + slender finial tip!)
            let sway_x = (hash2(cx, cz, seed.wrapping_add(17)) - 0.5) * 0.9;
            let sway_z = (hash2(cz, cx, seed.wrapping_add(31)) - 0.5) * 0.9;
            let p0 = Vec3::new(cx as f32, y0 as f32, cz as f32);
            let pc = Vec3::new(
                cx as f32 + sway_x * 0.6,
                y0 as f32 + (h as f32) * 0.5,
                cz as f32 + sway_z * 0.6,
            );
            let p1 = Vec3::new(
                cx as f32 + sway_x,
                y0 as f32 + (h - 2) as f32,
                cz as f32 + sway_z,
            );
            wood_blocks += draw_wood_curve(
                world,
                WoodCurve {
                    p0,
                    pc,
                    p1,
                    r0: 0.52,
                    r1: 0.45,
                },
                pal.wood,
                pal.wood,
                &mut wood_cells,
            );
            let start_dy = if h <= 8 { 1 } else { 2 };
            for dy in start_dy..=(h + 1) {
                let t = (dy - start_dy) as f32 / (h + 2 - start_dy).max(1) as f32;
                let center = Vec3::quad_bezier(p0, pc, p1, t.clamp(0.0, 1.0));
                let profile = (t * PI).sin().powf(0.52) * (1.28 - 0.50 * t);
                let rad = (profile * (h as f32 * 0.25).clamp(2.0, 3.3)).max(0.50);
                let ri = rad.ceil() as i32;
                let ccx = center.x.round() as i32;
                let ccz = center.z.round() as i32;
                for dx in -ri..=ri {
                    for dz in -ri..=ri {
                        let d = ((dx * dx + dz * dz) as f32).sqrt();
                        let n = noise3(
                            (ccx + dx) as f32 * 0.6,
                            (y0 + dy) as f32 * 0.5,
                            (ccz + dz) as f32 * 0.6,
                            seed,
                        );
                        if d + (n - 0.5) * 0.55 <= rad {
                            let wy = y0 + dy;
                            if !wood_cells.contains(&(ccx + dx, wy, ccz + dz))
                                && world.get_id(ccx + dx, wy, ccz + dz) == 0
                            {
                                let blk = if n > 0.66 {
                                    pal.leaf_alt
                                } else {
                                    pal.leaf_main
                                };
                                world.set_id(ccx + dx, wy, ccz + dz, blk);
                                leaf_blocks += 1;
                                drip_bounds[0] = drip_bounds[0].min(ccx + dx);
                                drip_bounds[1] = drip_bounds[1].max(ccx + dx);
                                drip_bounds[2] = drip_bounds[2].min(ccz + dz);
                                drip_bounds[3] = drip_bounds[3].max(ccz + dz);
                            }
                        }
                    }
                }
            }
            // Slender flame spire top
            let tip_x = p1.x.round() as i32;
            let tip_z = p1.z.round() as i32;
            for dy in 1..=2 {
                let wy = (y0 + h + dy).min(world.max_y_limit);
                if world.get_id(tip_x, wy, tip_z) == 0 {
                    world.set_id(tip_x, wy, tip_z, pal.leaf_main);
                    leaf_blocks += 1;
                }
            }
        }

        "dead_tree" => {
            // Gnarled Weathered Dead Tree with jagged bare antler boughs & twigs
            let p0 = Vec3::new(cx as f32, y0 as f32, cz as f32);
            let pc = Vec3::new(
                cx as f32 + ldx * 0.25,
                y0 as f32 + h as f32 * 0.52,
                cz as f32 + ldz * 0.25,
            );
            let p1 = Vec3::new(
                cx as f32 + ldx,
                y0 as f32 + h as f32 * 0.85,
                cz as f32 + ldz,
            );
            wood_blocks += draw_wood_curve(
                world,
                WoodCurve {
                    p0,
                    pc,
                    p1,
                    r0: base_r.max(0.9),
                    r1: 0.45,
                },
                pal.wood,
                pal.twig,
                &mut wood_cells,
            );
            for bi in 0..5 {
                let frac = 0.48 + bi as f32 * 0.12;
                let b0 = Vec3::quad_bezier(p0, pc, p1, frac.min(0.95));
                let ang = bi as f32 * 1.42 + hash2(bi, cx, seed.wrapping_add(53));
                let reach = (h as f32 * (0.34 + hash2(cz, bi, seed.wrapping_add(77)) * 0.22))
                    .clamp(2.5, 5.5);
                let b1 = Vec3::new(
                    b0.x + ang.cos() * reach,
                    b0.y + 1.8 + (bi % 2) as f32 * 1.4,
                    b0.z + ang.sin() * reach,
                );
                let bc = Vec3::new(lerp(b0.x, b1.x, 0.5), b0.y + 0.4, lerp(b0.z, b1.z, 0.5));
                wood_blocks += draw_wood_curve(
                    world,
                    WoodCurve {
                        p0: b0,
                        pc: bc,
                        p1: b1,
                        r0: 0.58,
                        r1: 0.36,
                    },
                    pal.wood,
                    pal.twig,
                    &mut wood_cells,
                );
            }
        }

        _ => {
            // Spreading Crown Skeleton: Ancient Oak / Cherry / Maple / Ginkgo / Birch / Acacia / Dark Oak / Jungle / Mangrove / Pale Oak / Fantasy
            let is_flat_umbrella = species == "acacia";
            let is_vase = matches!(species, "cherry" | "maple");
            let is_tall_slender = species == "birch";
            let is_solid_autumn = matches!(species, "maple" | "ginkgo");
            let trunk_top_frac = if is_vase {
                0.58
            } else if is_tall_slender {
                0.76
            } else {
                0.64
            };

            let p0 = Vec3::new(cx as f32, y0 as f32, cz as f32);
            let pc = Vec3::new(
                cx as f32 + ldx * 0.35 - ldz * 0.15,
                y0 as f32 + h as f32 * trunk_top_frac * 0.55,
                cz as f32 + ldz * 0.35 + ldx * 0.15,
            );
            let p1 = Vec3::new(
                cx as f32 + ldx,
                y0 as f32 + h as f32 * trunk_top_frac,
                cz as f32 + ldz,
            );
            let trunk_r0 = if is_tall_slender {
                (base_r * 0.72).max(0.58)
            } else {
                base_r
            };
            wood_blocks += draw_wood_curve(
                world,
                WoodCurve {
                    p0,
                    pc,
                    p1,
                    r0: trunk_r0,
                    r1: 0.58,
                },
                pal.wood,
                pal.twig,
                &mut wood_cells,
            );

            let bough_count = match species {
                "birch" => 5,
                "acacia" => 4,
                "cherry" | "maple" | "ginkgo" => 6,
                _ => {
                    if h >= 13 {
                        6
                    } else {
                        5
                    }
                }
            };
            for bi in 0..bough_count {
                let ang = (bi as f32 / bough_count as f32) * 2.0 * PI
                    + hash2(bi, cx, seed.wrapping_add(109)) * 0.55;
                let frac = (0.62 + (bi % 3) as f32 * 0.16).min(0.98);
                let b0 = Vec3::quad_bezier(p0, pc, p1, frac);
                let spread = if is_flat_umbrella {
                    h as f32 * 0.48
                } else if is_vase {
                    h as f32 * 0.46
                } else if is_tall_slender {
                    h as f32 * 0.28
                } else {
                    h as f32 * 0.38
                };
                let reach = (spread * (0.78 + hash2(bi, cz, seed.wrapping_add(163)) * 0.42))
                    .clamp(2.2, 7.2);
                let lift = if is_flat_umbrella {
                    h as f32 * 0.30
                } else if is_tall_slender {
                    h as f32 * 0.26
                } else {
                    h as f32 * (0.24 + (bi % 2) as f32 * 0.12)
                };
                let b1 = Vec3::new(
                    b0.x + ang.cos() * reach,
                    b0.y + lift,
                    b0.z + ang.sin() * reach,
                );
                let bc = Vec3::new(
                    lerp(b0.x, b1.x, 0.52),
                    lerp(b0.y, b1.y, if is_vase { 0.35 } else { 0.62 }),
                    lerp(b0.z, b1.z, 0.52),
                );
                wood_blocks += draw_wood_curve(
                    world,
                    WoodCurve {
                        p0: b0,
                        pc: bc,
                        p1: b1,
                        r0: 0.62,
                        r1: 0.40,
                    },
                    pal.wood,
                    pal.twig,
                    &mut wood_cells,
                );

                // Sculpted airy foliage pad perched over each primary bough tip!
                let prx = if is_flat_umbrella {
                    (reach * 0.72).clamp(2.8, 4.8)
                } else {
                    (reach * 0.62).clamp(2.2, 4.4)
                };
                let pry = if is_flat_umbrella {
                    1.15
                } else if is_solid_autumn {
                    (prx * 0.42).clamp(1.2, 2.0)
                } else if is_vase {
                    (prx * 0.54).clamp(1.5, 2.5)
                } else {
                    (prx * 0.64).clamp(1.6, 2.8)
                };
                let prz = (prx * (0.82 + hash2(bi, cx ^ cz, seed.wrapping_add(277)) * 0.32))
                    .clamp(2.0, 4.4);
                let porosity = if is_solid_autumn {
                    0.42
                } else if matches!(species, "cherry" | "birch") {
                    0.28
                } else {
                    0.18
                };
                leaf_blocks += place_foliage_pad(
                    world,
                    FoliagePadSpec {
                        center: [b1.x, b1.y + if is_flat_umbrella { 0.5 } else { 0.9 }, b1.z],
                        radii: [prx, pry, prz],
                        porosity,
                        flat_underside: is_flat_umbrella || is_vase,
                        snow_cap,
                        seed: seed.wrapping_add(bi as u32 * 97 + 13),
                    },
                    &pal,
                    &wood_cells,
                    &mut drip_bounds,
                );

                // Secondary sub-twig & smaller offset cloud for rich silhouette break-up
                if reach >= 3.2 {
                    let s_ang = ang + if bi % 2 == 0 { 0.68 } else { -0.68 };
                    let sb0 = Vec3::quad_bezier(b0, bc, b1, 0.58);
                    let sb1 = Vec3::new(
                        sb0.x + s_ang.cos() * (reach * 0.48),
                        sb0.y + 1.3,
                        sb0.z + s_ang.sin() * (reach * 0.48),
                    );
                    wood_blocks += draw_wood_curve(
                        world,
                        WoodCurve {
                            p0: sb0,
                            pc: sb0,
                            p1: sb1,
                            r0: 0.45,
                            r1: 0.38,
                        },
                        pal.wood,
                        pal.twig,
                        &mut wood_cells,
                    );
                    leaf_blocks += place_foliage_pad(
                        world,
                        FoliagePadSpec {
                            center: [sb1.x, sb1.y + 0.7, sb1.z],
                            radii: [prx * 0.68, pry * 0.78, prz * 0.68],
                            porosity: porosity + 0.04,
                            flat_underside: is_flat_umbrella,
                            snow_cap,
                            seed: seed.wrapping_add(bi as u32 * 151 + 41),
                        },
                        &pal,
                        &wood_cells,
                        &mut drip_bounds,
                    );
                }

                // Hanging accents for pale_oak / fantasy / jungle / mangrove
                if matches!(species, "pale_oak" | "fantasy" | "jungle" | "mangrove")
                    && pal.hanging_a != 0
                {
                    for k in 0..3 {
                        let ha = ang + (k as f32 - 1.0) * 0.6;
                        let hx = (b1.x + ha.cos() * (prx * 0.65)).round() as i32;
                        let hz = (b1.z + ha.sin() * (prx * 0.65)).round() as i32;
                        let start_hy = (b1.y - 0.5).round() as i32;
                        let hlen = 2 + (hash2(hx, hz, seed.wrapping_add(613)) * 3.0) as i32;
                        for dy in 0..hlen {
                            let wy = start_hy - dy;
                            if wy <= y0 + 2 || world.get_id(hx, wy, hz) != 0 {
                                break;
                            }
                            if world.get_id(hx, wy + 1, hz) != 0 {
                                world.set_id(hx, wy, hz, pal.hanging_a);
                                leaf_blocks += 1;
                            }
                        }
                    }
                }
            }

            // Crown summit dome so center canopy feels cohesive yet naturally layered
            if !is_flat_umbrella {
                let top_r = (h as f32 * if is_tall_slender { 0.24 } else { 0.30 }).clamp(2.2, 4.4);
                leaf_blocks += place_foliage_pad(
                    world,
                    FoliagePadSpec {
                        center: [p1.x, p1.y + h as f32 * 0.28, p1.z],
                        radii: [top_r, (top_r * 0.62).clamp(1.6, 2.8), top_r],
                        porosity: 0.20,
                        flat_underside: is_vase,
                        snow_cap,
                        seed: seed.wrapping_add(887),
                    },
                    &pal,
                    &wood_cells,
                    &mut drip_bounds,
                );
            }
        }
    }

    // 3) Ground Petal / Fallen-Leaf / Moss Scatter under Canopy Drip Line
    let litter_density = match species {
        "cherry" | "maple" | "ginkgo" => 0.42,
        "dead_tree" => 0.0,
        _ => 0.20,
    };
    let litter_blocks = if leaf_litter && litter_density > 0.0 {
        scatter_ground_litter(world, [cx, y0, cz], drip_bounds, litter_density, &pal, seed)
    } else {
        0
    };

    json!({
        "kind": "custom_tree",
        "species": species,
        "origin": [cx, y0, cz],
        "height": h,
        "seed": seed,
        "wood_blocks": wood_blocks,
        "leaf_blocks": leaf_blocks,
        "litter_blocks": litter_blocks,
        "all_leaves_persistent": true
    })
}
