use super::{hash2, j_bool, j_f32, j_i32, j_str};
use crate::world::World;
use serde_json::Value;
use std::collections::HashSet;

/// Hard safety cap on a single `fill_box` volume to prevent accidental OOM / write-lock freezes
/// from malformed LLM coordinates (e.g. `x1 = 100_000`). 16M voxels covers a 256×256×244 solid cube.
pub const MAX_FILL_BOX_VOLUME: i64 = 16_000_000;

type ValidatedBoxBounds = (i32, i32, i32, i32, i32, i32, i64);

pub(super) fn validate_box_bounds(
    p0: [i32; 3],
    p1: [i32; 3],
    min_y: i32,
    max_y: i32,
) -> Result<ValidatedBoxBounds, String> {
    let (ax0, ax1) = (p0[0].min(p1[0]), p0[0].max(p1[0]));
    let (ay0, ay1) = (p0[1].min(p1[1]), p0[1].max(p1[1]));
    let (az0, az1) = (p0[2].min(p1[2]), p0[2].max(p1[2]));
    if ay0 < min_y || ay1 > max_y {
        return Err(format!(
            "fill_box Y range [{}..={}] exceeds world vertical limits [{}..={}]",
            ay0, ay1, min_y, max_y
        ));
    }
    let dx = (ax1 as i64) - (ax0 as i64) + 1;
    let dy = (ay1 as i64) - (ay0 as i64) + 1;
    let dz = (az1 as i64) - (az0 as i64) + 1;
    let vol = dx.saturating_mul(dy).saturating_mul(dz);
    if vol <= 0 || vol > MAX_FILL_BOX_VOLUME {
        return Err(format!(
            "fill_box volume {} ({}×{}×{}) exceeds safety cap of {} blocks; split into smaller regions or check coordinates.",
            vol, dx, dy, dz, MAX_FILL_BOX_VOLUME
        ));
    }
    Ok((ax0, ax1, ay0, ay1, az0, az1, vol))
}

pub fn op_fill_box(world: &mut World, args: &Value) -> Result<HashSet<(i32, i32)>, String> {
    crate::mcp::contracts::validate_dims_and_coords("ouranix_fill_box", args)?;
    crate::mcp::contracts::validate_world_block_args(world, "ouranix_fill_box", args)?;
    let x0 = j_i32(args, "x0", 0);
    let y0 = j_i32(args, "y0", 64);
    let z0 = j_i32(args, "z0", 0);
    let x1 = j_i32(args, "x1", x0);
    let y1 = j_i32(args, "y1", y0);
    let z1 = j_i32(args, "z1", z0);
    let (ax0, ax1, ay0, ay1, az0, az1, vol) = validate_box_bounds(
        [x0, y0, z0],
        [x1, y1, z1],
        world.min_y_limit,
        world.max_y_limit,
    )?;

    let hollow = j_bool(args, "hollow", false);
    let blk = world
        .palette
        .get_or_insert(j_str(args, "block", "stone_bricks"));
    let alt_spec = args.get("alt_block").and_then(|v| v.as_str());
    let alt_id = alt_spec
        .map(|s| world.palette.get_or_insert(s))
        .unwrap_or(blk);
    let alt_p = j_f32(args, "alt_prob", 0.0);

    let tx_lbl = j_str(args, "label", "fill_box");
    world.begin_tx(tx_lbl, vol > 120_000);
    for x in ax0..=ax1 {
        for y in ay0..=ay1 {
            for z in az0..=az1 {
                if hollow && x > ax0 && x < ax1 && y > ay0 && y < ay1 && z > az0 && z < az1 {
                    continue;
                }
                let id = if alt_p > 0.0 && hash2(x ^ y, z, 71) < alt_p {
                    alt_id
                } else {
                    blk
                };
                world.set_id(x, y, z, id);
            }
        }
    }
    Ok(world.commit_tx())
}

pub fn op_set_blocks(world: &mut World, args: &Value) -> HashSet<(i32, i32)> {
    op_set_blocks_with_stats(world, args).0
}

/// Set blocks at standard `1×` resolution OR compile `2×` (`2×2×2` octants) / `4×` (`4×4×4` 4px micro-grid)
/// sub-voxel ASCII elevation/floorplan matrices & coordinates automatically into legal MC stairs/slabs/walls/trapdoors/panes!
pub fn op_set_blocks_with_stats(
    world: &mut World,
    args: &Value,
) -> (
    HashSet<(i32, i32)>,
    Option<crate::subvoxel::SubVoxelCompileStats>,
) {
    let blocks_arr = args.get("blocks").and_then(|v| v.as_array());
    let layers_arr = args.get("layers").and_then(|v| v.as_array());
    if blocks_arr.is_none() && layers_arr.is_none() {
        return (HashSet::new(), None);
    }

    let subvoxel_scale = args
        .get("subvoxel_scale")
        .and_then(|v| v.as_i64())
        .map(|v| match v {
            4 => 4i32,
            2 => 2i32,
            _ => 1i32,
        })
        .unwrap_or(1);

    if subvoxel_scale > 1 {
        let has_explicit_origin = args.get("origin").is_some()
            || args.get("ox").is_some()
            || args.get("oy").is_some()
            || args.get("oz").is_some();
        let origin = if let Some(oa) = args.get("origin").and_then(|v| v.as_array()) {
            [
                oa.first().and_then(|v| v.as_i64()).unwrap_or(0) as i32,
                oa.get(1).and_then(|v| v.as_i64()).unwrap_or(64) as i32,
                oa.get(2).and_then(|v| v.as_i64()).unwrap_or(0) as i32,
            ]
        } else if has_explicit_origin || layers_arr.is_some() {
            [
                j_i32(args, "ox", j_i32(args, "x", 0)),
                j_i32(args, "oy", j_i32(args, "y", 64)),
                j_i32(args, "oz", j_i32(args, "z", 0)),
            ]
        } else {
            [0, 0, 0]
        };

        let opts = crate::subvoxel::CompileOptions::from_args(args);
        let mut grid = crate::subvoxel::SubVoxelGrid::new(subvoxel_scale, origin);

        if let Some(layers) = layers_arr {
            let plane = j_str(args, "plane", "xz").trim().to_ascii_lowercase();
            let flip_h = j_bool(args, "flip_h", false);
            let bottom_up = j_bool(args, "bottom_up", false);

            let mut char_to_spec: std::collections::HashMap<char, Option<String>> =
                std::collections::HashMap::new();
            char_to_spec.insert('.', None); // skip existing
            char_to_spec.insert('_', Some("air".to_string())); // explicit sub-voxel carve
            if let Some(leg) = args.get("legend").and_then(|v| v.as_object()) {
                for (k, v) in leg {
                    if let (Some(ch), Some(spec)) = (k.chars().next(), v.as_str()) {
                        let st = spec.trim();
                        if st.eq_ignore_ascii_case("skip") || st.is_empty() {
                            char_to_spec.insert(ch, None);
                        } else {
                            char_to_spec.insert(ch, Some(st.to_string()));
                        }
                    }
                }
            }

            for (li, layer_val) in layers.iter().enumerate() {
                let (depth_sv, rows_opt) = if let Some(arr) = layer_val.as_array() {
                    (li as i32, Some(arr))
                } else if let Some(obj) = layer_val.as_object() {
                    let coord = match plane.as_str() {
                        "xy" => obj
                            .get("dz")
                            .or_else(|| obj.get("d"))
                            .or_else(|| obj.get("z"))
                            .and_then(|v| v.as_i64())
                            .map(|v| v as i32)
                            .unwrap_or(li as i32),
                        "zy" | "yz" => obj
                            .get("dx")
                            .or_else(|| obj.get("d"))
                            .or_else(|| obj.get("x"))
                            .and_then(|v| v.as_i64())
                            .map(|v| v as i32)
                            .unwrap_or(li as i32),
                        _ => obj
                            .get("dy")
                            .or_else(|| obj.get("d"))
                            .or_else(|| obj.get("y"))
                            .and_then(|v| v.as_i64())
                            .map(|v| v as i32)
                            .unwrap_or(li as i32),
                    };
                    (coord, obj.get("rows").and_then(|v| v.as_array()))
                } else {
                    continue;
                };
                let Some(rows) = rows_opt else { continue };
                let n_rows = rows.len() as i32;
                for (ri, row_v) in rows.iter().enumerate() {
                    let Some(row_s) = row_v.as_str() else {
                        continue;
                    };
                    let tokens: Vec<char> = row_s.chars().filter(|c| !c.is_whitespace()).collect();
                    let n_cols = tokens.len() as i32;
                    for (ci, ch) in tokens.into_iter().enumerate() {
                        let Some(Some(spec)) = char_to_spec.get(&ch) else {
                            continue;
                        };
                        let col_eff = if flip_h {
                            n_cols - 1 - ci as i32
                        } else {
                            ci as i32
                        };
                        let (sx, sy, sz) = match plane.as_str() {
                            "xy" => {
                                let sy = if bottom_up {
                                    ri as i32
                                } else {
                                    n_rows - 1 - ri as i32
                                };
                                (col_eff, sy, depth_sv)
                            }
                            "zy" | "yz" => {
                                let sy = if bottom_up {
                                    ri as i32
                                } else {
                                    n_rows - 1 - ri as i32
                                };
                                (depth_sv, sy, col_eff)
                            }
                            _ => (col_eff, depth_sv, ri as i32),
                        };
                        grid.set_sub(
                            if opts.merge_existing {
                                Some(&*world)
                            } else {
                                None
                            },
                            sx,
                            sy,
                            sz,
                            spec,
                        );
                    }
                }
            }
        }

        if let Some(list) = blocks_arr {
            for item in list {
                let sx = j_i32(item, "x", 0);
                let sy = j_i32(item, "y", 0);
                let sz = j_i32(item, "z", 0);
                let spec = j_str(item, "block", "stone_bricks");
                grid.set_sub(
                    if opts.merge_existing {
                        Some(&*world)
                    } else {
                        None
                    },
                    sx,
                    sy,
                    sz,
                    spec,
                );
            }
        }

        let (stats, dirty) =
            grid.compile_into_world(world, &format!("set_blocks_{}x", subvoxel_scale), &opts);
        return (dirty, Some(stats));
    }

    let approx_n = blocks_arr.map_or(0, |a| a.len()) + layers_arr.map_or(0, |a| a.len() * 256);
    let tx_lbl = j_str(args, "label", "set_blocks");
    world.begin_tx(tx_lbl, approx_n > 80_000);

    // 1. Optional 2D Layered ASCII Blueprint Matrix (`origin` + `legend` + `layers`, supporting horizontal `plane="xz"` AND vertical elevations `plane="xy"` / `plane="zy"`!)
    // Built-in defaults: '.' = skip existing block, '_' = minecraft:air, whitespace ignored for crisp alignment.
    if let Some(layers) = layers_arr {
        let (ox, oy, oz) = if let Some(oa) = args.get("origin").and_then(|v| v.as_array()) {
            (
                oa.first().and_then(|v| v.as_i64()).unwrap_or(0) as i32,
                oa.get(1).and_then(|v| v.as_i64()).unwrap_or(64) as i32,
                oa.get(2).and_then(|v| v.as_i64()).unwrap_or(0) as i32,
            )
        } else {
            (
                j_i32(args, "ox", j_i32(args, "x", 0)),
                j_i32(args, "oy", j_i32(args, "y", 64)),
                j_i32(args, "oz", j_i32(args, "z", 0)),
            )
        };
        let plane = j_str(args, "plane", "xz").trim().to_ascii_lowercase();
        let flip_h = j_bool(args, "flip_h", false);
        let bottom_up = j_bool(args, "bottom_up", false);

        let mut char_to_id: std::collections::HashMap<char, Option<u16>> =
            std::collections::HashMap::new();
        char_to_id.insert('.', None); // skip by default
        char_to_id.insert('_', Some(0)); // explicit air by default
        if let Some(leg) = args.get("legend").and_then(|v| v.as_object()) {
            for (k, v) in leg {
                let mut chars = k.chars();
                if let Some(ch) = chars.next()
                    && let Some(spec) = v.as_str()
                {
                    let st = spec.trim();
                    if st.eq_ignore_ascii_case("skip") || st.is_empty() {
                        char_to_id.insert(ch, None);
                    } else {
                        let bid = world.palette.get_or_insert(st);
                        char_to_id.insert(ch, Some(bid));
                    }
                }
            }
        }

        for (li, layer_val) in layers.iter().enumerate() {
            let (depth_coord, rows_opt) = if let Some(arr) = layer_val.as_array() {
                let base = match plane.as_str() {
                    "xy" => oz,
                    "zy" | "yz" => ox,
                    _ => oy,
                };
                (base + li as i32, Some(arr))
            } else if let Some(obj) = layer_val.as_object() {
                let coord = match plane.as_str() {
                    "xy" => {
                        if let Some(z_abs) = obj.get("z").and_then(|v| v.as_i64()) {
                            z_abs as i32
                        } else if let Some(dz) = obj
                            .get("dz")
                            .or_else(|| obj.get("d"))
                            .and_then(|v| v.as_i64())
                        {
                            oz + dz as i32
                        } else {
                            oz + li as i32
                        }
                    }
                    "zy" | "yz" => {
                        if let Some(x_abs) = obj.get("x").and_then(|v| v.as_i64()) {
                            x_abs as i32
                        } else if let Some(dx) = obj
                            .get("dx")
                            .or_else(|| obj.get("d"))
                            .and_then(|v| v.as_i64())
                        {
                            ox + dx as i32
                        } else {
                            ox + li as i32
                        }
                    }
                    _ => {
                        if let Some(y_abs) = obj.get("y").and_then(|v| v.as_i64()) {
                            y_abs as i32
                        } else if let Some(dy) = obj
                            .get("dy")
                            .or_else(|| obj.get("d"))
                            .and_then(|v| v.as_i64())
                        {
                            oy + dy as i32
                        } else {
                            oy + li as i32
                        }
                    }
                };
                let rows = obj.get("rows").and_then(|v| v.as_array());
                (coord, rows)
            } else {
                continue;
            };
            let Some(rows) = rows_opt else { continue };
            let n_rows = rows.len() as i32;
            for (ri, row_v) in rows.iter().enumerate() {
                let Some(row_s) = row_v.as_str() else {
                    continue;
                };
                let tokens: Vec<char> = row_s.chars().filter(|c| !c.is_whitespace()).collect();
                let n_cols = tokens.len() as i32;
                for (ci, ch) in tokens.into_iter().enumerate() {
                    let Some(Some(bid)) = char_to_id.get(&ch) else {
                        continue;
                    };
                    let col_eff = if flip_h {
                        n_cols - 1 - ci as i32
                    } else {
                        ci as i32
                    };
                    match plane.as_str() {
                        "xy" => {
                            let wy = if bottom_up {
                                oy + ri as i32
                            } else {
                                oy + (n_rows - 1 - ri as i32)
                            };
                            world.set_id(ox + col_eff, wy, depth_coord, *bid);
                        }
                        "zy" | "yz" => {
                            let wy = if bottom_up {
                                oy + ri as i32
                            } else {
                                oy + (n_rows - 1 - ri as i32)
                            };
                            world.set_id(depth_coord, wy, oz + col_eff, *bid);
                        }
                        _ => {
                            world.set_id(ox + col_eff, depth_coord, oz + ri as i32, *bid);
                        }
                    }
                }
            }
        }
    }

    // 2. Individual explicit blocks list `[{x, y, z, block}]` (applied after layers so surgical overrides win!)
    if let Some(list) = blocks_arr {
        for item in list {
            let x = j_i32(item, "x", 0);
            let y = j_i32(item, "y", 64);
            let z = j_i32(item, "z", 0);
            let bid = world
                .palette
                .get_or_insert(j_str(item, "block", "stone_bricks"));
            world.set_id(x, y, z, bid);
        }
    }

    (world.commit_tx(), None)
}
