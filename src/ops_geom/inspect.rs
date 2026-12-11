use super::replace_and_be::{glob_match, parse_bounds_args};
use super::{j_bool, j_f32, j_i32, j_str};
use crate::world::World;
use serde_json::Value;
use std::collections::{HashMap, HashSet, VecDeque};

pub fn op_inspect_region(
    world: &mut World,
    args: &Value,
) -> Result<(serde_json::Value, HashSet<(i32, i32)>), String> {
    let mode = j_str(args, "mode", "palette_stats").trim().to_lowercase();
    let (xa, xb, ya, yb, za, zb) = parse_bounds_args(world, args)?;
    let box_vol = ((xb - xa + 1).max(0) as u64)
        .saturating_mul((yb - ya + 1).max(0) as u64)
        .saturating_mul((zb - za + 1).max(0) as u64);

    match mode.as_str() {
        "palette_stats" | "stats" => {
            let detailed = j_bool(args, "detailed_states", false);
            let top_n = j_i32(args, "top_n", 30).clamp(1, 100) as usize;
            let mut counts: HashMap<String, usize> = HashMap::new();
            let mut biome_counts: HashMap<String, usize> = HashMap::new();
            let mut non_air = 0usize;
            let (mut ox0, mut ox1) = (i32::MAX, i32::MIN);
            let (mut oy0, mut oy1) = (i32::MAX, i32::MIN);
            let (mut oz0, mut oz1) = (i32::MAX, i32::MIN);

            let cx0 = xa.div_euclid(16);
            let cx1 = xb.div_euclid(16);
            let cz0 = za.div_euclid(16);
            let cz1 = zb.div_euclid(16);
            let sy0 = ya.div_euclid(16);
            let sy1 = yb.div_euclid(16);

            for (&(cx, cz), col) in &world.chunks {
                if cx < cx0 || cx > cx1 || cz < cz0 || cz > cz1 {
                    continue;
                }
                let bx0 = cx * 16;
                let bz0 = cz * 16;
                // Sample 4x4 biome cells inside box
                for bz_cell in 0..4 {
                    let wz = bz0 + bz_cell * 4;
                    if wz + 3 < za || wz > zb {
                        continue;
                    }
                    for bx_cell in 0..4 {
                        let wx = bx0 + bx_cell * 4;
                        if wx + 3 < xa || wx > xb {
                            continue;
                        }
                        let bid = col.biomes[(bz_cell as usize) * 4 + (bx_cell as usize)];
                        let bname = world.biome_name(bid).to_string();
                        *biome_counts.entry(bname).or_insert(0) += 1;
                    }
                }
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
                                non_air += 1;
                                ox0 = ox0.min(wx);
                                ox1 = ox1.max(wx);
                                oy0 = oy0.min(wy);
                                oy1 = oy1.max(wy);
                                oz0 = oz0.min(wz);
                                oz1 = oz1.max(wz);
                                let vis = world.palette.vis(gid);
                                let key = if detailed {
                                    vis.full_spec
                                        .strip_prefix("minecraft:")
                                        .unwrap_or(&vis.full_spec)
                                        .to_string()
                                } else {
                                    vis.base_name.clone()
                                };
                                *counts.entry(key).or_insert(0) += 1;
                            }
                        }
                    }
                }
            }

            let mut sorted: Vec<(String, usize)> = counts.into_iter().collect();
            sorted.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
            let top_blocks: Vec<Value> = sorted
                .iter()
                .take(top_n)
                .map(|(k, c)| {
                    let pct = if non_air > 0 {
                        (*c as f64 * 1000.0 / non_air as f64).round() / 10.0
                    } else {
                        0.0
                    };
                    serde_json::json!({ "block": k, "count": c, "pct": pct })
                })
                .collect();

            let mut bes: Vec<Value> = Vec::new();
            for (&(bx, by, bz), be) in &world.block_entities {
                if bx >= xa && bx <= xb && by >= ya && by <= yb && bz >= za && bz <= zb {
                    bes.push(serde_json::json!({
                        "x": bx, "y": by, "z": bz, "kind": be.kind,
                        "front_lines": be.front_lines,
                        "patterns": be.patterns.len(),
                        "items": be.items.len()
                    }));
                }
            }
            let occupied = if non_air > 0 {
                Some(serde_json::json!({
                    "min_x": ox0, "max_x": ox1, "min_y": oy0, "max_y": oy1, "min_z": oz0, "max_z": oz1
                }))
            } else {
                None
            };

            Ok((
                serde_json::json!({
                    "ok": true,
                    "mode": "palette_stats",
                    "query_bounds": [xa, ya, za, xb, yb, zb],
                    "box_volume": box_vol,
                    "non_air_blocks": non_air,
                    "air_blocks": box_vol.saturating_sub(non_air as u64),
                    "unique_materials": sorted.len(),
                    "occupied_bounds": occupied,
                    "top_blocks": top_blocks,
                    "biomes": biome_counts,
                    "custom_block_entities": bes
                }),
                HashSet::new(),
            ))
        }
        "blocks" => {
            let max_blocks = j_i32(args, "max_blocks", 500).clamp(1, 4000) as usize;
            let include_air = j_bool(args, "include_air", false);
            let filter_raw = j_str(args, "filter", "").trim().to_lowercase();
            let filter = filter_raw.strip_prefix("minecraft:").unwrap_or(&filter_raw);
            let mut out: Vec<Value> = Vec::new();
            let mut total_matched = 0usize;

            if include_air {
                if box_vol > 250_000 {
                    return Err(format!(
                        "include_air=true box volume {} exceeds 250k safety limit; pass tighter bounds",
                        box_vol
                    ));
                }
                for wy in ya..=yb {
                    for wz in za..=zb {
                        for wx in xa..=xb {
                            let gid = world.get_id(wx, wy, wz);
                            let vis = world.palette.vis(gid);
                            let short = vis
                                .full_spec
                                .strip_prefix("minecraft:")
                                .unwrap_or(&vis.full_spec);
                            if !filter.is_empty()
                                && !short.contains(filter)
                                && !glob_match(filter, &vis.base_name)
                            {
                                continue;
                            }
                            total_matched += 1;
                            if out.len() < max_blocks {
                                out.push(serde_json::json!({ "x": wx, "y": wy, "z": wz, "block": short }));
                            }
                        }
                    }
                }
            } else {
                let cx0 = xa.div_euclid(16);
                let cx1 = xb.div_euclid(16);
                let cz0 = za.div_euclid(16);
                let cz1 = zb.div_euclid(16);
                let sy0 = ya.div_euclid(16);
                let sy1 = yb.div_euclid(16);
                let mut keys: Vec<(i32, i32)> = world
                    .chunks
                    .keys()
                    .copied()
                    .filter(|&(cx, cz)| cx >= cx0 && cx <= cx1 && cz >= cz0 && cz <= cz1)
                    .collect();
                keys.sort();
                for (cx, cz) in keys {
                    let col = &world.chunks[&(cx, cz)];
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
                                    let vis = world.palette.vis(gid);
                                    let short = vis
                                        .full_spec
                                        .strip_prefix("minecraft:")
                                        .unwrap_or(&vis.full_spec);
                                    if !filter.is_empty()
                                        && !short.contains(filter)
                                        && !glob_match(filter, &vis.base_name)
                                    {
                                        continue;
                                    }
                                    total_matched += 1;
                                    if out.len() < max_blocks {
                                        out.push(serde_json::json!({ "x": wx, "y": wy, "z": wz, "block": short }));
                                    }
                                }
                            }
                        }
                    }
                }
            }

            Ok((
                serde_json::json!({
                    "ok": true,
                    "mode": "blocks",
                    "query_bounds": [xa, ya, za, xb, yb, zb],
                    "returned": out.len(),
                    "total_matched": total_matched,
                    "truncated": total_matched > out.len(),
                    "blocks": out
                }),
                HashSet::new(),
            ))
        }
        "slice_2d" | "slice" => {
            let y = j_i32(args, "y", (ya + yb) / 2);
            let max_span = 64;
            let (sx0, sx1) = if xb - xa + 1 > max_span {
                let mid = (xa + xb) / 2;
                (mid - max_span / 2, mid - max_span / 2 + max_span - 1)
            } else {
                (xa, xb)
            };
            let (sz0, sz1) = if zb - za + 1 > max_span {
                let mid = (za + zb) / 2;
                (mid - max_span / 2, mid - max_span / 2 + max_span - 1)
            } else {
                (za, zb)
            };

            let mut freq: HashMap<String, usize> = HashMap::new();
            for wz in sz0..=sz1 {
                for wx in sx0..=sx1 {
                    let gid = world.get_id(wx, y, wz);
                    if gid != 0 {
                        let bn = world.palette.vis(gid).base_name.clone();
                        if bn != "water" {
                            *freq.entry(bn).or_insert(0) += 1;
                        }
                    }
                }
            }
            let mut top: Vec<(String, usize)> = freq.into_iter().collect();
            top.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

            const SYMS: &[u8] = b"#ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789@$%&+=*";
            let mut blk_to_ch: HashMap<String, char> = HashMap::new();
            let mut legend = serde_json::Map::new();
            legend.insert(".".into(), Value::String("air".into()));
            for (idx, (bn, _)) in top.iter().enumerate() {
                let ch = if idx < SYMS.len() {
                    SYMS[idx] as char
                } else {
                    '?'
                };
                blk_to_ch.insert(bn.clone(), ch);
                if idx < SYMS.len() {
                    legend.insert(ch.to_string(), Value::String(bn.clone()));
                }
            }

            let mut rows: Vec<String> = Vec::with_capacity((sz1 - sz0 + 1) as usize);
            let mut saw_water = false;
            for wz in sz0..=sz1 {
                let mut row = String::with_capacity((sx1 - sx0 + 1) as usize);
                for wx in sx0..=sx1 {
                    let gid = world.get_id(wx, y, wz);
                    if gid == 0 {
                        row.push('.');
                    } else {
                        let bn = &world.palette.vis(gid).base_name;
                        if bn == "water" {
                            saw_water = true;
                            row.push('~');
                        } else {
                            row.push(*blk_to_ch.get(bn).unwrap_or(&'?'));
                        }
                    }
                }
                rows.push(row);
            }
            if saw_water {
                legend.insert("~".into(), Value::String("water".into()));
            }

            Ok((
                serde_json::json!({
                    "ok": true,
                    "mode": "slice_2d",
                    "y": y,
                    "x_range": [sx0, sx1],
                    "z_range": [sz0, sz1],
                    "legend": Value::Object(legend),
                    "rows": rows
                }),
                HashSet::new(),
            ))
        }
        "audit_floating" => {
            let auto_remove_max = j_i32(args, "auto_remove_max_size", 0).max(0) as usize;
            let largest_is_grounded = j_bool(args, "largest_is_grounded", true);
            let cx0 = xa.div_euclid(16);
            let cx1 = xb.div_euclid(16);
            let cz0 = za.div_euclid(16);
            let cz1 = zb.div_euclid(16);
            let sy0 = ya.div_euclid(16);
            let sy1 = yb.div_euclid(16);

            let mut solids: HashSet<(i32, i32, i32)> = HashSet::new();
            const MAX_AUDIT_VOXELS: usize = 5_000_000;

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
                                let bn = &world.palette.vis(gid).base_name;
                                if bn == "water" || bn == "lava" {
                                    continue;
                                }
                                if solids.len() >= MAX_AUDIT_VOXELS {
                                    return Err(format!(
                                        "audit_floating region exceeds {} solid voxels; inspect a tighter sub-box",
                                        MAX_AUDIT_VOXELS
                                    ));
                                }
                                solids.insert((wx, wy, wz));
                            }
                        }
                    }
                }
            }

            let is_solid_outside = |w: &World, x: i32, y: i32, z: i32| -> bool {
                let id = w.get_id(x, y, z);
                if id == 0 {
                    return false;
                }
                let bn = &w.palette.vis(id).base_name;
                bn != "water" && bn != "lava"
            };

            type ConnectedComponent = (bool, Vec<(i32, i32, i32)>);
            let mut visited: HashSet<(i32, i32, i32)> = HashSet::with_capacity(solids.len());
            let mut comps: Vec<ConnectedComponent> = Vec::new();
            let dirs = [
                (1, 0, 0),
                (-1, 0, 0),
                (0, 1, 0),
                (0, -1, 0),
                (0, 0, 1),
                (0, 0, -1),
            ];

            for &start in &solids {
                if visited.contains(&start) {
                    continue;
                }
                let mut q = VecDeque::new();
                let mut members = Vec::new();
                let mut grounded = false;
                visited.insert(start);
                q.push_back(start);

                while let Some((x, y, z)) = q.pop_front() {
                    if y == ya || y <= world.min_y_limit {
                        grounded = true;
                    } else if !grounded {
                        let cid = world.get_id(x, y, z);
                        if cid != 0 {
                            let bn = world.palette.vis(cid).base_name.as_str();
                            // Water-surface plants (`lily_pad`, `frogspawn`) and submerged aquatic flora
                            // resting on or inside a grounded water/ice body are validly grounded.
                            let is_water_supported_flora = matches!(
                                bn,
                                "lily_pad"
                                    | "frogspawn"
                                    | "kelp"
                                    | "kelp_plant"
                                    | "seagrass"
                                    | "tall_seagrass"
                                    | "sea_pickle"
                            ) || (bn.ends_with("_coral")
                                && !bn.ends_with("_coral_block"))
                                || bn.ends_with("_coral_fan");
                            if is_water_supported_flora
                                && crate::enclosure::is_water_or_ice_grounded_support(
                                    world, x, y, z, ya,
                                )
                            {
                                grounded = true;
                            }
                        }
                    }
                    members.push((x, y, z));
                    for (dx, dy, dz) in dirs {
                        let nx = x + dx;
                        let ny = y + dy;
                        let nz = z + dz;
                        if nx < xa || nx > xb || ny < ya || ny > yb || nz < za || nz > zb {
                            if !grounded && is_solid_outside(world, nx, ny, nz) {
                                grounded = true;
                            }
                            continue;
                        }
                        if solids.contains(&(nx, ny, nz)) && visited.insert((nx, ny, nz)) {
                            q.push_back((nx, ny, nz));
                        }
                    }
                }
                comps.push((grounded, members));
            }

            // Treat the single largest connected component as grounded anchor (works even for sky islands!)
            if largest_is_grounded
                && !comps.is_empty()
                && let Some((best_i, _)) = comps.iter().enumerate().max_by_key(|(_, c)| c.1.len())
            {
                comps[best_i].0 = true;
            }

            // Collect grounded voxels so diagonal cantilevered eave ornaments can be checked against grounded roof corners
            let mut grounded_solids: HashSet<(i32, i32, i32)> = HashSet::new();
            for (grounded, members) in &comps {
                if *grounded {
                    grounded_solids.extend(members.iter().copied());
                }
            }

            let mut floating_clusters: Vec<Value> = Vec::new();
            let mut floating_voxels = 0usize;
            let mut to_remove: Vec<(i32, i32, i32)> = Vec::new();
            let mut removed_clusters = 0usize;
            let mut exempted_eave_ornaments = 0usize;

            // Sort smallest/most notable first
            comps.sort_by_key(|(_, m)| m.len());
            // Promote 26-connected botanical canopy fringes iteratively into `grounded_solids`
            // so organic curved tree leaves don't emit false floating clusters while truly detached
            // floating debris (distance >= 2) is still caught!
            let mut floating_comps: Vec<Vec<(i32, i32, i32)>> = Vec::new();
            for (grounded, members) in comps {
                if !grounded {
                    floating_comps.push(members);
                }
            }
            for _pass in 0..2 {
                let mut next_floating: Vec<Vec<(i32, i32, i32)>> =
                    Vec::with_capacity(floating_comps.len());
                let mut promoted_any = false;
                for members in floating_comps {
                    if crate::enclosure::is_diagonal_botanical_canopy_exempt(
                        world,
                        &members,
                        &grounded_solids,
                    ) {
                        grounded_solids.extend(members.iter().copied());
                        promoted_any = true;
                    } else {
                        next_floating.push(members);
                    }
                }
                floating_comps = next_floating;
                if !promoted_any {
                    break;
                }
            }

            for members in floating_comps {
                if crate::enclosure::is_diagonal_eave_ornament_exempt(
                    world,
                    &members,
                    &grounded_solids,
                ) {
                    exempted_eave_ornaments += 1;
                    continue;
                }
                floating_voxels += members.len();
                let (mut fx0, mut fx1) = (i32::MAX, i32::MIN);
                let (mut fy0, mut fy1) = (i32::MAX, i32::MIN);
                let (mut fz0, mut fz1) = (i32::MAX, i32::MIN);
                for &(x, y, z) in &members {
                    fx0 = fx0.min(x);
                    fx1 = fx1.max(x);
                    fy0 = fy0.min(y);
                    fy1 = fy1.max(y);
                    fz0 = fz0.min(z);
                    fz1 = fz1.max(z);
                }
                let sample_blk = world
                    .palette
                    .vis(world.get_id(members[0].0, members[0].1, members[0].2))
                    .base_name
                    .clone();
                let will_remove = auto_remove_max > 0 && members.len() <= auto_remove_max;
                if will_remove {
                    removed_clusters += 1;
                    to_remove.extend_from_slice(&members);
                }
                if floating_clusters.len() < 40 {
                    floating_clusters.push(serde_json::json!({
                        "size": members.len(),
                        "sample_block": sample_blk,
                        "bbox": [fx0, fy0, fz0, fx1, fy1, fz1],
                        "removed": will_remove
                    }));
                }
            }

            let removed_voxels = to_remove.len();
            let dirty = if !to_remove.is_empty() {
                world.begin_tx("audit_floating_clean", removed_voxels > 60_000);
                for (x, y, z) in to_remove {
                    world.set_id(x, y, z, 0);
                }
                world.commit_tx()
            } else {
                HashSet::new()
            };

            // Run MC physical gravity & directional/hanging attachment audit after any debris removal
            let att_report =
                crate::enclosure::audit_block_attachments(world, [xa, ya, za, xb, yb, zb]);
            let att_json: Vec<Value> = att_report
                .violations
                .iter()
                .map(|v| {
                    serde_json::json!({
                        "pos": v.pos,
                        "block": v.block,
                        "rule": v.rule.as_str(),
                        "expected_support": v.expected_support,
                        "reason": v.reason
                    })
                })
                .collect();

            Ok((
                serde_json::json!({
                    "ok": true,
                    "mode": "audit_floating",
                    "query_bounds": [xa, ya, za, xb, yb, zb],
                    "solid_voxels_checked": solids.len(),
                    "floating_clusters": floating_clusters.len(),
                    "floating_voxels": floating_voxels,
                    "exempted_eave_ornaments": exempted_eave_ornaments,
                    "gravity_violations": att_report.gravity_violations,
                    "attachment_violation_count": att_report.gravity_violations + att_report.attachment_violations,
                    "attachment_violations": att_json,
                    "removed_clusters": removed_clusters,
                    "removed_voxels": removed_voxels,
                    "dirty_chunks": dirty.len(),
                    "clusters": floating_clusters
                }),
                dirty,
            ))
        }
        "audit_micro" => {
            // Vanilla-first Micro-Architecture Structural & Sub-Voxel Quality Auditor!
            // Detects incomplete doors/beds, unsupported torches/pots/lanterns/carpets/wall-mounted decor,
            // floating reversed open trapdoors, unjoined stair corners, and blocked doorways.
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
            fn back_dir(facing: &str) -> (i32, i32) {
                match facing {
                    "north" => (0, 1),
                    "south" => (0, -1),
                    "west" => (1, 0),
                    "east" => (-1, 0),
                    _ => (0, 1),
                }
            }
            fn is_air_or_water(w: &World, x: i32, y: i32, z: i32) -> bool {
                let id = w.get_id(x, y, z);
                id == 0 || w.palette.vis(id).is_water
            }

            let cx0 = xa.div_euclid(16);
            let cx1 = xb.div_euclid(16);
            let cz0 = za.div_euclid(16);
            let cz1 = zb.div_euclid(16);
            let sy0 = ya.div_euclid(16);
            let sy1 = yb.div_euclid(16);

            let mut total_solid = 0usize;
            let mut sub_voxel_blocks = 0usize;
            let mut distinct_mats: HashSet<String> = HashSet::new();
            let (mut bx_min, mut bx_max) = (i32::MAX, i32::MIN);
            let (mut by_min, mut by_max) = (i32::MAX, i32::MIN);
            let (mut bz_min, mut bz_max) = (i32::MAX, i32::MIN);

            let mut incomplete_doors: Vec<Value> = Vec::new();
            let mut incomplete_beds: Vec<Value> = Vec::new();
            let mut unsupported_decor: Vec<Value> = Vec::new();
            let mut floating_open_trapdoors: Vec<Value> = Vec::new();
            let mut unjoined_stair_corners: Vec<Value> = Vec::new();
            let mut blocked_doorways: Vec<Value> = Vec::new();
            const MAX_PER_CAT: usize = 30;
            const MAX_MICRO_VOXELS: usize = 500_000;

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
                                let vis = world.palette.vis(gid);
                                if vis.is_water || vis.base_name == "lava" {
                                    continue;
                                }
                                total_solid += 1;
                                if total_solid > MAX_MICRO_VOXELS {
                                    return Err(format!(
                                        "audit_micro region exceeds {} solid voxels; pass a tighter bounding box around the building",
                                        MAX_MICRO_VOXELS
                                    ));
                                }
                                if vis.shape != crate::palette::BlockShape::FullCube {
                                    sub_voxel_blocks += 1;
                                }
                                distinct_mats.insert(vis.base_name.clone());
                                bx_min = bx_min.min(wx);
                                bx_max = bx_max.max(wx);
                                by_min = by_min.min(wy);
                                by_max = by_max.max(wy);
                                bz_min = bz_min.min(wz);
                                bz_max = bz_max.max(wz);

                                let base = vis.base_name.as_str();
                                let spec = vis.full_spec.as_str();

                                // 1. Incomplete 2-block doors + blocked doorway check
                                if base.ends_with("_door") {
                                    let half = prop_val(spec, "half").unwrap_or("lower");
                                    if half == "lower" {
                                        let abv = world.palette.vis(world.get_id(wx, wy + 1, wz));
                                        if (!abv.base_name.ends_with("_door")
                                            || prop_val(&abv.full_spec, "half") != Some("upper"))
                                            && incomplete_doors.len() < MAX_PER_CAT
                                        {
                                            incomplete_doors.push(serde_json::json!({
                                                    "pos": [wx, wy, wz],
                                                    "block": spec,
                                                    "reason": "lower door missing matching half=upper above"
                                                }));
                                        }
                                        let facing = prop_val(spec, "facing").unwrap_or("north");
                                        let (bdx, bdz) = back_dir(facing);
                                        let front_blocked = world
                                            .palette
                                            .vis(world.get_id(wx - bdx, wy, wz - bdz))
                                            .is_full_cube
                                            || world
                                                .palette
                                                .vis(world.get_id(wx - bdx, wy + 1, wz - bdz))
                                                .is_full_cube;
                                        let back_blocked = world
                                            .palette
                                            .vis(world.get_id(wx + bdx, wy, wz + bdz))
                                            .is_full_cube
                                            || world
                                                .palette
                                                .vis(world.get_id(wx + bdx, wy + 1, wz + bdz))
                                                .is_full_cube;
                                        if front_blocked
                                            && back_blocked
                                            && blocked_doorways.len() < MAX_PER_CAT
                                        {
                                            blocked_doorways.push(serde_json::json!({
                                                "pos": [wx, wy, wz],
                                                "block": spec,
                                                "reason": "doorway blocked on both front and back sides"
                                            }));
                                        }
                                    } else if half == "upper" {
                                        let blw = world.palette.vis(world.get_id(wx, wy - 1, wz));
                                        if !blw.base_name.ends_with("_door")
                                            && incomplete_doors.len() < MAX_PER_CAT
                                        {
                                            incomplete_doors.push(serde_json::json!({
                                                "pos": [wx, wy, wz],
                                                "block": spec,
                                                "reason": "upper door missing half=lower below"
                                            }));
                                        }
                                    }
                                }

                                // 2. Incomplete 2-block beds
                                if base.ends_with("_bed") {
                                    let has_pair = [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(
                                        |&(dx, dz)| {
                                            world
                                                .palette
                                                .vis(world.get_id(wx + dx, wy, wz + dz))
                                                .base_name
                                                == base
                                        },
                                    );
                                    if !has_pair && incomplete_beds.len() < MAX_PER_CAT {
                                        incomplete_beds.push(serde_json::json!({
                                            "pos": [wx, wy, wz],
                                            "block": spec,
                                            "reason": "single bed block missing matching head/foot neighbor"
                                        }));
                                    }
                                }

                                // 3. Unsupported floor/ceiling/wall micro-decor
                                let is_unlit_pergola_campfire = (base == "campfire"
                                    || base == "soul_campfire")
                                    && prop_val(spec, "lit") == Some("false")
                                    && (!is_air_or_water(world, wx + 1, wy, wz)
                                        || !is_air_or_water(world, wx - 1, wy, wz)
                                        || !is_air_or_water(world, wx, wy, wz + 1)
                                        || !is_air_or_water(world, wx, wy, wz - 1));
                                let is_floor_decor = !is_unlit_pergola_campfire
                                    && (matches!(
                                        base,
                                        "torch"
                                            | "soul_torch"
                                            | "redstone_torch"
                                            | "flower_pot"
                                            | "cake"
                                            | "lectern"
                                            | "campfire"
                                            | "soul_campfire"
                                            | "brewing_stand"
                                            | "rail"
                                            | "powered_rail"
                                            | "detector_rail"
                                            | "activator_rail"
                                            | "candle"
                                            | "decorated_pot"
                                    ) || base.starts_with("potted_")
                                        || base.ends_with("_carpet")
                                        || base.ends_with("_pressure_plate")
                                        || base.ends_with("_candle"));
                                let low_gap_support_reason =
                                    |world: &World,
                                     x: i32,
                                     y: i32,
                                     z: i32|
                                     -> Option<&'static str> {
                                        let bid = world.get_id(x, y, z);
                                        if bid == 0 {
                                            return None;
                                        }
                                        match world.palette.vis(bid).shape {
                                            crate::palette::BlockShape::SlabBottom => Some(
                                                "floating 0.5 blocks above bottom slab — change support slab to [type=top] or full block",
                                            ),
                                            crate::palette::BlockShape::Trapdoor {
                                                open: false,
                                                top: false,
                                                ..
                                            } => Some(
                                                "floating ~0.81 blocks above bottom trapdoor — change support trapdoor to [half=top] or full block",
                                            ),
                                            crate::palette::BlockShape::Stair {
                                                top: false,
                                                ..
                                            } => Some(
                                                "floating over lower half of upright stair — change support stair to [half=top] or full block",
                                            ),
                                            _ => None,
                                        }
                                    };
                                if is_floor_decor && is_air_or_water(world, wx, wy - 1, wz) {
                                    if unsupported_decor.len() < MAX_PER_CAT {
                                        unsupported_decor.push(serde_json::json!({
                                            "pos": [wx, wy, wz],
                                            "block": spec,
                                            "reason": "floor decor resting on air/water"
                                        }));
                                    }
                                } else if is_floor_decor
                                    && let Some(gap_reason) =
                                        low_gap_support_reason(world, wx, wy - 1, wz)
                                {
                                    if unsupported_decor.len() < MAX_PER_CAT {
                                        unsupported_decor.push(serde_json::json!({
                                            "pos": [wx, wy, wz],
                                            "block": spec,
                                            "reason": gap_reason
                                        }));
                                    }
                                } else if base == "lantern"
                                    || base == "soul_lantern"
                                    || base == "copper_lantern"
                                    || base.ends_with("_lantern")
                                {
                                    let hanging = prop_val(spec, "hanging") == Some("true");
                                    if hanging && is_air_or_water(world, wx, wy + 1, wz) {
                                        if unsupported_decor.len() < MAX_PER_CAT {
                                            unsupported_decor.push(serde_json::json!({
                                                "pos": [wx, wy, wz],
                                                "block": spec,
                                                "reason": "hanging=true lantern has air above"
                                            }));
                                        }
                                    } else if !hanging
                                        && is_air_or_water(world, wx, wy - 1, wz)
                                        && unsupported_decor.len() < MAX_PER_CAT
                                    {
                                        unsupported_decor.push(serde_json::json!({
                                                "pos": [wx, wy, wz],
                                                "block": spec,
                                                "reason": "standing lantern has air below (set hanging=true or place support)"
                                            }));
                                    } else if !hanging
                                        && let Some(gap_reason) =
                                            low_gap_support_reason(world, wx, wy - 1, wz)
                                        && unsupported_decor.len() < MAX_PER_CAT
                                    {
                                        unsupported_decor.push(serde_json::json!({
                                            "pos": [wx, wy, wz],
                                            "block": spec,
                                            "reason": gap_reason
                                        }));
                                    }
                                } else if base.ends_with("_hanging_sign")
                                    && !base.ends_with("_wall_hanging_sign")
                                {
                                    if is_air_or_water(world, wx, wy + 1, wz)
                                        && unsupported_decor.len() < MAX_PER_CAT
                                    {
                                        unsupported_decor.push(serde_json::json!({
                                            "pos": [wx, wy, wz],
                                            "block": spec,
                                            "reason": "ceiling hanging_sign has air above"
                                        }));
                                    }
                                } else if base == "wall_torch"
                                    || base == "soul_wall_torch"
                                    || base == "redstone_wall_torch"
                                    || base.ends_with("_wall_sign")
                                    || base.ends_with("_wall_banner")
                                    || base == "ladder"
                                    || base == "tripwire_hook"
                                    || (base.ends_with("_button")
                                        && prop_val(spec, "face") == Some("wall"))
                                {
                                    let facing = prop_val(spec, "facing").unwrap_or("north");
                                    let (bdx, bdz) = back_dir(facing);
                                    if is_air_or_water(world, wx + bdx, wy, wz + bdz)
                                        && unsupported_decor.len() < MAX_PER_CAT
                                    {
                                        unsupported_decor.push(serde_json::json!({
                                            "pos": [wx, wy, wz],
                                            "block": spec,
                                            "reason": format!("wall-mounted block facing={} has air behind at ({},{},{})", facing, wx + bdx, wy, wz + bdz)
                                        }));
                                    }
                                }

                                // 4. Floating or reversed open trapdoors (classic AI micro-build error!)
                                if base.ends_with("_trapdoor")
                                    && prop_val(spec, "open") == Some("true")
                                {
                                    let facing = prop_val(spec, "facing").unwrap_or("north");
                                    let (bdx, bdz) = back_dir(facing);
                                    let back_empty = is_air_or_water(world, wx + bdx, wy, wz + bdz);
                                    if back_empty {
                                        let any_anchor = [
                                            (1, 0, 0),
                                            (-1, 0, 0),
                                            (0, 1, 0),
                                            (0, -1, 0),
                                            (0, 0, 1),
                                            (0, 0, -1),
                                        ]
                                        .iter()
                                        .any(|&(dx, dy, dz)| {
                                            !is_air_or_water(world, wx + dx, wy + dy, wz + dz)
                                        });
                                        let front_solid =
                                            !is_air_or_water(world, wx - bdx, wy, wz - bdz);
                                        if (!any_anchor || front_solid)
                                            && floating_open_trapdoors.len() < MAX_PER_CAT
                                        {
                                            floating_open_trapdoors.push(serde_json::json!({
                                                "pos": [wx, wy, wz],
                                                "block": spec,
                                                "reason": if !any_anchor {
                                                    "open trapdoor completely floating in air"
                                                } else {
                                                    "open trapdoor facing may be reversed (solid block is in front, air behind hinge face)"
                                                }
                                            }));
                                        }
                                    }
                                }

                                // 5. Unjoined perpendicular stair corners (hint to run ouranix_resolve_world)
                                if let crate::palette::BlockShape::Stair {
                                    facing,
                                    top,
                                    shape_kind,
                                } = vis.shape
                                    && shape_kind == 0
                                    && unjoined_stair_corners.len() < MAX_PER_CAT
                                {
                                    let (fdx, fdz) = match facing {
                                        0 => (0, -1),
                                        1 => (0, 1),
                                        2 => (-1, 0),
                                        _ => (1, 0),
                                    };
                                    let opp = match facing {
                                        0 => 1,
                                        1 => 0,
                                        2 => 3,
                                        _ => 2,
                                    };
                                    let check_perp = |nx: i32, nz: i32| -> bool {
                                        matches!(
                                            world.palette.vis(world.get_id(nx, wy, nz)).shape,
                                            crate::palette::BlockShape::Stair { facing: nf, top: nt, .. }
                                            if nt == top && nf != facing && nf != opp
                                        )
                                    };
                                    if check_perp(wx + fdx, wz + fdz)
                                        || check_perp(wx - fdx, wz - fdz)
                                    {
                                        unjoined_stair_corners.push(serde_json::json!({
                                                "pos": [wx, wy, wz],
                                                "block": spec,
                                                "reason": "perpendicular stair neighbor still shape=straight (run ouranix_resolve_world)"
                                            }));
                                    }
                                }
                            }
                        }
                    }
                }
            }

            let sub_pct = if total_solid > 0 {
                ((sub_voxel_blocks as f64 / total_solid as f64) * 1000.0).round() / 10.0
            } else {
                0.0
            };
            let issue_count = incomplete_doors.len()
                + incomplete_beds.len()
                + unsupported_decor.len()
                + floating_open_trapdoors.len()
                + unjoined_stair_corners.len()
                + blocked_doorways.len();
            let bbox_size = if bx_max >= bx_min {
                [
                    bx_max - bx_min + 1,
                    by_max - by_min + 1,
                    bz_max - bz_min + 1,
                ]
            } else {
                [0, 0, 0]
            };

            Ok((
                serde_json::json!({
                    "ok": true,
                    "mode": "audit_micro",
                    "query_bounds": [xa, ya, za, xb, yb, zb],
                    "bbox_size": bbox_size,
                    "total_solid_blocks": total_solid,
                    "sub_voxel_blocks": sub_voxel_blocks,
                    "sub_voxel_ratio_pct": sub_pct,
                    "distinct_materials": distinct_mats.len(),
                    "issue_count": issue_count,
                    "incomplete_doors": incomplete_doors,
                    "incomplete_beds": incomplete_beds,
                    "unsupported_decor": unsupported_decor,
                    "floating_open_trapdoors": floating_open_trapdoors,
                    "unjoined_stair_corners": unjoined_stair_corners,
                    "blocked_doorways": blocked_doorways
                }),
                HashSet::new(),
            ))
        }
        "audit_interior" => {
            let walk_start = args
                .get("walk_start")
                .and_then(|v| v.as_array())
                .and_then(|a| {
                    if a.len() == 3 {
                        Some([
                            a[0].as_i64()? as i32,
                            a[1].as_i64()? as i32,
                            a[2].as_i64()? as i32,
                        ])
                    } else {
                        None
                    }
                });
            let max_rooms = j_i32(args, "max_rooms", 64).clamp(1, 256) as usize;
            let rep = crate::interior::analyze_interior(
                world,
                [xa, ya, za, xb, yb, zb],
                walk_start,
                max_rooms,
            )?;
            Ok((rep.to_json(), HashSet::new()))
        }
        "text_audit" | "audit_all" => {
            let rep = crate::text_vision::run_text_audit(world, args)?;
            Ok((rep, HashSet::new()))
        }
        "audit_macro" | "macro_audit" => {
            let rep = crate::macro_arch::run_macro_audit(world, args)?;
            Ok((rep, HashSet::new()))
        }
        "audit_enclosure" | "audit_leaks" | "enclosure_audit" => {
            let rep = crate::enclosure::run_enclosure_audit(world, args)?;
            Ok((rep, HashSet::new()))
        }
        "audit_chinese" | "chinese_audit" | "audit_east_asian" => {
            let rep = crate::enclosure::run_chinese_audit(world, args)?;
            Ok((rep, HashSet::new()))
        }
        "audit_perception" | "perception_audit" | "audit_gestalt" => {
            let rep = crate::morphogen::run_perception_audit(world, args)?;
            Ok((rep, HashSet::new()))
        }
        "audit_night_lighting" | "night_audit" | "audit_lighting" => {
            let rep = crate::macro_arch::run_night_lighting_audit(world, args);
            Ok((rep, HashSet::new()))
        }
        "audit_composition" | "composition_audit" | "audit_hierarchy" => {
            let rep = crate::macro_arch::run_composition_audit(world, args);
            Ok((rep, HashSet::new()))
        }
        _ => Err(format!(
            "Unknown inspect mode '{}'; use palette_stats|blocks|slice_2d|audit_floating|audit_micro|audit_interior|text_audit|audit_macro|audit_enclosure|audit_chinese|audit_perception|audit_night_lighting|audit_composition|material_list",
            mode
        )),
    }
}

pub fn op_erode_terrain(
    world: &mut World,
    args: &Value,
) -> Result<(serde_json::Value, HashSet<(i32, i32)>), String> {
    let cx = j_i32(args, "cx", 0);
    let cz = j_i32(args, "cz", 0);
    let rx = j_i32(args, "rx", j_i32(args, "radius", 96)).clamp(8, 512);
    let rz = j_i32(args, "rz", rx).clamp(8, 512);
    let w_span = (rx * 2 + 1) as usize;
    let d_span = (rz * 2 + 1) as usize;
    let x0 = cx - rx;
    let z0 = cz - rz;

    let droplets = args
        .get("droplets")
        .or_else(|| args.get("iterations"))
        .and_then(|v| v.as_u64())
        .map(|v| (v as u32).clamp(200, 500_000))
        .unwrap_or(((w_span * d_span) as u32).clamp(16_000, 200_000));
    let strength = j_f32(args, "strength", 1.0).clamp(0.15, 3.0);
    let water_y = j_i32(args, "water_y", 62);
    let snow_y = j_i32(args, "snow_y", 180);
    let repaint_strata = j_bool(args, "repaint_strata", true);
    let seed = j_i32(args, "seed", 2026) as u32;

    // Sample existing solid terrain height (skipping leaves, logs, water, flowers so structures/trees aren't misread as cliffs!)
    let mut orig_h = vec![0i32; w_span * d_span];
    let mut has_col = vec![false; w_span * d_span];
    let mut sum_h = 0i64;
    let mut cnt_h = 0i64;

    for dz in 0..d_span {
        let wz = z0 + dz as i32;
        for dx in 0..w_span {
            let wx = x0 + dx as i32;
            let top = world.surface_y(wx, wz, None);
            if top > world.min_y_limit {
                let mut ty = top;
                while ty > world.min_y_limit {
                    let id = world.get_id(wx, ty, wz);
                    if id == 0 {
                        ty -= 1;
                        continue;
                    }
                    let bn = &world.palette.vis(id).base_name;
                    if bn == "water"
                        || bn.ends_with("_leaves")
                        || bn.ends_with("_log")
                        || bn == "short_grass"
                        || bn == "fern"
                    {
                        ty -= 1;
                        continue;
                    }
                    break;
                }
                orig_h[dz * w_span + dx] = ty;
                has_col[dz * w_span + dx] = true;
                sum_h += ty as i64;
                cnt_h += 1;
            }
        }
    }
    if cnt_h == 0 {
        return Err(
            "No terrain found inside erosion bounds; sculpt terrain first or adjust cx/cz/rx/rz"
                .into(),
        );
    }
    let avg_h = (sum_h / cnt_h) as f32;
    let heights_in: Vec<f32> = (0..w_span * d_span)
        .map(|i| if has_col[i] { orig_h[i] as f32 } else { avg_h })
        .collect();

    let (eroded_h, wear, used_gpu) = crate::ops::erode_heightmap_gpu_or_cpu(
        &heights_in,
        w_span,
        d_span,
        droplets,
        strength,
        seed,
    );

    let id_rock = world.palette.get_or_insert(j_str(args, "rock", "stone"));
    let id_cliff = world
        .palette
        .get_or_insert(j_str(args, "cliff", "andesite"));
    let id_tuff = world.palette.get_or_insert("tuff");
    let id_gravel = world.palette.get_or_insert(j_str(args, "scree", "gravel"));
    let id_cobble = world.palette.get_or_insert("cobblestone");
    let id_snow = world.palette.get_or_insert("snow_block");
    let id_water = world.palette.get_or_insert("water");

    let lo_clamp = world.min_y_limit + 2;
    let hi_clamp = world.max_y_limit - 4;
    let mut carved_cols = 0usize;
    let mut deposited_cols = 0usize;

    world.begin_tx("erode_terrain", w_span * d_span > 8_000);
    for dz in 0..d_span {
        let wz = z0 + dz as i32;
        for dx in 0..w_span {
            let idx = dz * w_span + dx;
            if !has_col[idx] {
                continue;
            }
            let wx = x0 + dx as i32;
            let oh = orig_h[idx];
            let nh = (eroded_h[idx].round() as i32).clamp(lo_clamp, hi_clamp);
            let wv = wear[idx];
            if nh < oh {
                carved_cols += 1;
                for y in (nh + 1)..=oh {
                    world.set_id(wx, y, wz, if y <= water_y { id_water } else { 0 });
                }
            } else if nh > oh {
                deposited_cols += 1;
                for y in (oh + 1)..=nh {
                    let dep_blk = if y == nh {
                        if nh >= snow_y {
                            id_snow
                        } else if (wx + wz).rem_euclid(3) == 0 {
                            id_cobble
                        } else {
                            id_gravel
                        }
                    } else {
                        id_rock
                    };
                    world.set_id(wx, y, wz, dep_blk);
                }
            }
            if repaint_strata && nh >= water_y {
                if wv < -0.55 {
                    let gully_blk = if (nh + (wx ^ wz)).rem_euclid(4) == 0 {
                        id_tuff
                    } else if wv < -1.4 {
                        id_cliff
                    } else {
                        id_rock
                    };
                    world.set_id(wx, nh, wz, gully_blk);
                } else if wv > 0.35 && nh < snow_y {
                    let scree_blk = if (wx + wz).rem_euclid(3) == 0 {
                        id_cobble
                    } else {
                        id_gravel
                    };
                    world.set_id(wx, nh, wz, scree_blk);
                }
            }
        }
    }
    let dirty = world.commit_tx();

    Ok((
        serde_json::json!({
            "ok": true,
            "used_gpu": used_gpu,
            "droplets": droplets,
            "strength": strength,
            "span": [w_span, d_span],
            "carved_columns": carved_cols,
            "deposited_columns": deposited_cols,
            "dirty_chunks": dirty.len()
        }),
        dirty,
    ))
}

/// --------------------------------------------------------------------------
/// v0.6.0: Global Semantic Radar & Elevation Survey (`ouranix_survey_map`)
/// Gives AI & creators an instant 10ms birds-eye semantic map, elevation heatmap,
/// landmark peaks, and ranked open/bare buildable zones across any world!
/// --------------------------------------------------------------------------
fn classify_surface_char(base: &str) -> char {
    if base == "air" {
        return '.';
    }
    if base == "water"
        || base == "ice"
        || base == "blue_ice"
        || base == "lapis_block"
        || base.contains("stained_glass")
    {
        return 'W';
    }
    if base == "sand" || base == "red_sand" || base.contains("sandstone") {
        return 'S';
    }
    if base.contains("quartz")
        || base == "packed_ice"
        || base == "snow_block"
        || base == "snow"
        || base == "calcite"
        || base == "white_concrete"
    {
        return 'Q';
    }
    if base.contains("red_")
        || base.contains("crimson")
        || base == "bricks"
        || base == "nether_bricks"
        || base == "terracotta"
    {
        return 'R';
    }
    if base.contains("black")
        || base == "coal_block"
        || base == "obsidian"
        || base.contains("deepslate")
    {
        return 'B';
    }
    if base.contains("leaves") || base.contains("log") || base.contains("wood") {
        return 'T';
    }
    if base == "dirt"
        || base == "coarse_dirt"
        || base == "podzol"
        || base == "soul_sand"
        || base == "brown_terracotta"
        || base == "gravel"
        || base == "mud"
    {
        return 'D';
    }
    if base.contains("grass")
        || base.contains("green_")
        || base.contains("lime_")
        || base == "moss_block"
    {
        return 'G';
    }
    if base == "stone"
        || base == "andesite"
        || base == "cobblestone"
        || base == "mossy_cobblestone"
        || base == "tuff"
        || base == "diorite"
        || base == "granite"
    {
        return 'M';
    }
    'A'
}

pub fn op_survey_map(world: &World, args: &Value) -> Result<Value, String> {
    let t0 = std::time::Instant::now();
    let occ = world
        .occupied_bounds()
        .ok_or_else(|| "World is empty; nothing to survey".to_string())?;

    let (x0, z0, x1, z1) = if let Some(arr) = args.get("bounds").and_then(|v| v.as_array()) {
        if arr.len() == 4 {
            let a0 = arr[0].as_i64().unwrap_or(occ[0] as i64) as i32;
            let a1 = arr[1].as_i64().unwrap_or(occ[2] as i64) as i32;
            let a2 = arr[2].as_i64().unwrap_or(occ[3] as i64) as i32;
            let a3 = arr[3].as_i64().unwrap_or(occ[5] as i64) as i32;
            (a0.min(a2), a1.min(a3), a0.max(a2), a1.max(a3))
        } else if arr.len() == 6 {
            let a0 = arr[0].as_i64().unwrap_or(occ[0] as i64) as i32;
            let a2 = arr[2].as_i64().unwrap_or(occ[2] as i64) as i32;
            let a3 = arr[3].as_i64().unwrap_or(occ[3] as i64) as i32;
            let a5 = arr[5].as_i64().unwrap_or(occ[5] as i64) as i32;
            (a0.min(a3), a2.min(a5), a0.max(a3), a2.max(a5))
        } else {
            (occ[0], occ[2], occ[3], occ[5])
        }
    } else {
        (occ[0], occ[2], occ[3], occ[5])
    };

    let grid = j_i32(args, "grid", 32).clamp(8, 64) as usize;
    let span_x = (x1 - x0 + 1).max(1) as f64;
    let span_z = (z1 - z0 + 1).max(1) as f64;
    let cell_x = span_x / grid as f64;
    let cell_z = span_z / grid as f64;

    let mut cells_ch = vec!['.'; grid * grid];
    let mut cells_y = vec![i32::MIN; grid * grid];
    let mut cells_blk = vec![String::from("air"); grid * grid];
    let mut cat_counts: HashMap<char, usize> = HashMap::new();
    let mut valid_cells = 0usize;
    let mut min_surf_y = i32::MAX;
    let mut max_surf_y = i32::MIN;

    for gz in 0..grid {
        let wz = z0 + ((gz as f64 + 0.5) * cell_z).floor() as i32;
        let wz = wz.clamp(z0, z1);
        for gx in 0..grid {
            let wx = x0 + ((gx as f64 + 0.5) * cell_x).floor() as i32;
            let wx = wx.clamp(x0, x1);
            let sy = world.surface_y(wx, wz, None);
            let idx = gz * grid + gx;
            if sy <= world.min_y_limit {
                cells_ch[idx] = '.';
                continue;
            }
            let bid = world.get_id(wx, sy, wz);
            if bid == 0 {
                cells_ch[idx] = '.';
                continue;
            }
            let bn = world.palette.vis(bid).base_name.clone();
            let ch = classify_surface_char(&bn);
            cells_ch[idx] = ch;
            cells_y[idx] = sy;
            cells_blk[idx] = bn;
            *cat_counts.entry(ch).or_insert(0) += 1;
            valid_cells += 1;
            min_surf_y = min_surf_y.min(sy);
            max_surf_y = max_surf_y.max(sy);
        }
    }

    let y_range = (max_surf_y - min_surf_y).max(1) as f64;
    let mut radar_rows: Vec<String> = Vec::with_capacity(grid);
    let mut elev_rows: Vec<String> = Vec::with_capacity(grid);
    for gz in 0..grid {
        let wz = z0 + ((gz as f64 + 0.5) * cell_z).floor() as i32;
        let mut r_s = String::with_capacity(grid);
        let mut e_s = String::with_capacity(grid);
        for gx in 0..grid {
            let idx = gz * grid + gx;
            r_s.push(cells_ch[idx]);
            if cells_y[idx] == i32::MIN {
                e_s.push('.');
            } else {
                let d = (((cells_y[idx] - min_surf_y) as f64 / y_range) * 9.0)
                    .round()
                    .clamp(0.0, 9.0) as u8;
                e_s.push((b'0' + d) as char);
            }
        }
        radar_rows.push(format!("z={:5} | {}", wz, r_s));
        elev_rows.push(format!("z={:5} | {}", wz, e_s));
    }

    // Detect connected open/buildable zones (D=bare wasteland, G=open grass, W=water bay, M=bare stone slope)
    let mut visited = vec![false; grid * grid];
    let mut zones: Vec<Value> = Vec::new();
    for gz in 0..grid {
        for gx in 0..grid {
            let start = gz * grid + gx;
            let ch = cells_ch[start];
            if visited[start] || !matches!(ch, 'D' | 'G' | 'W' | 'M' | 'S') {
                continue;
            }
            let mut q = std::collections::VecDeque::new();
            q.push_back((gx, gz));
            visited[start] = true;
            let mut members = Vec::new();
            while let Some((cx, cz)) = q.pop_front() {
                members.push((cx, cz));
                for (dx, dz) in [(1isize, 0isize), (-1, 0), (0, 1), (0, -1)] {
                    let nx = cx as isize + dx;
                    let nz = cz as isize + dz;
                    if nx >= 0 && nx < grid as isize && nz >= 0 && nz < grid as isize {
                        let ni = nz as usize * grid + nx as usize;
                        if !visited[ni] && cells_ch[ni] == ch {
                            visited[ni] = true;
                            q.push_back((nx as usize, nz as usize));
                        }
                    }
                }
            }
            if members.len() < 4 {
                continue;
            }
            let mut sx = 0.0f64;
            let mut sz = 0.0f64;
            let mut sy_sum = 0.0f64;
            let mut bmin_x = i32::MAX;
            let mut bmax_x = i32::MIN;
            let mut bmin_z = i32::MAX;
            let mut bmax_z = i32::MIN;
            let mut y_lo = i32::MAX;
            let mut y_hi = i32::MIN;
            for &(mx, mz) in &members {
                let wx = x0 + ((mx as f64 + 0.5) * cell_x).floor() as i32;
                let wz = z0 + ((mz as f64 + 0.5) * cell_z).floor() as i32;
                let wy = cells_y[mz * grid + mx];
                sx += wx as f64;
                sz += wz as f64;
                sy_sum += wy as f64;
                bmin_x = bmin_x.min(wx);
                bmax_x = bmax_x.max(wx);
                bmin_z = bmin_z.min(wz);
                bmax_z = bmax_z.max(wz);
                y_lo = y_lo.min(wy);
                y_hi = y_hi.max(wy);
            }
            let cnt = members.len() as f64;
            let avg_x = (sx / cnt).round() as i32;
            let avg_z = (sz / cnt).round() as i32;
            let avg_y = (sy_sum / cnt).round() as i32;
            let approx_area = (cnt * cell_x * cell_z).round() as usize;
            let label = match ch {
                'D' => "bare_wasteland_or_dirt",
                'G' => "open_grass_valley",
                'W' => "open_water_bay",
                'M' => "exposed_stone_cliff_or_ridge",
                'S' => "sandy_beach_or_desert",
                _ => "zone",
            };
            zones.push(serde_json::json!({
                "kind": label,
                "code": ch.to_string(),
                "cells": members.len(),
                "approx_area_blocks": approx_area,
                "center": [avg_x, avg_y, avg_z],
                "xz_bounds": [bmin_x, bmin_z, bmax_x, bmax_z],
                "elevation_range": [y_lo, y_hi]
            }));
        }
    }
    zones.sort_by(|a, b| {
        b["approx_area_blocks"]
            .as_u64()
            .unwrap_or(0)
            .cmp(&a["approx_area_blocks"].as_u64().unwrap_or(0))
    });
    zones.truncate(10);

    // Top 6 highest landmark peaks (spaced at least 2 grid cells apart)
    let mut cand_peaks: Vec<(i32, usize, usize)> = Vec::new();
    for gz in 0..grid {
        for gx in 0..grid {
            let y = cells_y[gz * grid + gx];
            if y > i32::MIN {
                cand_peaks.push((y, gx, gz));
            }
        }
    }
    cand_peaks.sort_by_key(|b| std::cmp::Reverse(b.0));
    let mut peaks: Vec<Value> = Vec::new();
    let mut chosen_p: Vec<(usize, usize)> = Vec::new();
    for (py, gx, gz) in cand_peaks {
        if chosen_p
            .iter()
            .any(|&(px, pz)| px.abs_diff(gx) <= 2 && pz.abs_diff(gz) <= 2)
        {
            continue;
        }
        let wx = x0 + ((gx as f64 + 0.5) * cell_x).floor() as i32;
        let wz = z0 + ((gz as f64 + 0.5) * cell_z).floor() as i32;
        peaks.push(serde_json::json!({
            "pos": [wx, py, wz],
            "block": cells_blk[gz * grid + gx],
            "code": cells_ch[gz * grid + gx].to_string()
        }));
        chosen_p.push((gx, gz));
        if peaks.len() >= 6 {
            break;
        }
    }

    let mut summary = serde_json::Map::new();
    if valid_cells > 0 {
        for (ch, name) in [
            ('G', "grass_valley_pct"),
            ('D', "bare_dirt_pct"),
            ('W', "water_glass_pct"),
            ('T', "trees_leaves_pct"),
            ('M', "stone_cliffs_pct"),
            ('Q', "quartz_ice_palace_pct"),
            ('R', "red_crimson_builds_pct"),
            ('B', "dark_obsidian_pct"),
            ('S', "sand_beach_pct"),
            ('A', "other_builds_pct"),
        ] {
            let c = *cat_counts.get(&ch).unwrap_or(&0);
            if c > 0 {
                let pct = ((c as f64 / valid_cells as f64) * 1000.0).round() / 10.0;
                summary.insert(name.to_string(), serde_json::json!(pct));
            }
        }
    }

    let include_constraints = j_bool(args, "include_constraints", true);
    let site_constraints = if include_constraints {
        Some(crate::macro_arch::analyze_site_constraints(
            world, x0, z0, x1, z1,
        ))
    } else {
        None
    };
    let include_lynch = j_bool(args, "include_lynch", true);
    let lynch_five_elements = if include_lynch {
        Some(crate::morphogen::analyze_lynch_five_elements(
            world, x0, z0, x1, z1,
        ))
    } else {
        None
    };

    Ok(serde_json::json!({
        "ok": true,
        "occupied_bounds": occ,
        "survey_xz": [x0, z0, x1, z1],
        "grid": grid,
        "cell_size_xz": [(cell_x * 10.0).round() / 10.0, (cell_z * 10.0).round() / 10.0],
        "surface_y_range": [min_surf_y, max_surf_y],
        "legend": {
            "W": "water/ocean/glass_bay",
            "S": "sand/beach",
            "G": "grass/lush_valley",
            "D": "bare_dirt/wasteland",
            "T": "trees/leaves",
            "M": "stone/cliffs",
            "Q": "quartz/ice/white_builds",
            "R": "red/crimson/brick_builds",
            "B": "dark/obsidian/chess/signs",
            "A": "other_structures",
            ".": "empty_void"
        },
        "realm_summary": Value::Object(summary),
        "dominant_open_zones": zones,
        "highest_peaks": peaks,
        "site_constraints": site_constraints,
        "lynch_five_elements": lynch_five_elements,
        "radar_rows": radar_rows,
        "elevation_rows": elev_rows,
        "elapsed_ms": t0.elapsed().as_millis() as u64
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::palette::BlockShape;
    use serde_json::json;

    #[test]
    fn test_slab_half_canonicalization_and_audit_micro_floating_decor_on_bottom_slab() {
        let assets = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
        let mut w = World::new(&assets);
        w.reset("test_slab_micro".into(), -16, 255);

        // 1. Verify palette canonicalizes `*_slab[half=top]` -> `type=top` (SlabTop), while bare slab -> SlabBottom
        let bot_id = w.palette.get_or_insert("mangrove_slab");
        let top_alias_id = w.palette.get_or_insert("mangrove_slab[half=top]");
        let top_canon_id = w.palette.get_or_insert("mangrove_slab[type=top]");
        assert_eq!(w.palette.vis(bot_id).shape, BlockShape::SlabBottom);
        assert_eq!(w.palette.vis(top_alias_id).shape, BlockShape::SlabTop);
        assert_eq!(
            top_alias_id, top_canon_id,
            "mangrove_slab[half=top] must canonicalize to mangrove_slab[type=top]"
        );
        assert_eq!(
            w.palette.vis(top_alias_id).full_spec,
            "minecraft:mangrove_slab[type=top]"
        );

        // 2. Floor at y=64; table with bottom slab at (0,65,0) and top slab at (2,65,0)
        let planks = w.palette.get_or_insert("oak_planks");
        for z in -2..=2 {
            for x in -2..=4 {
                w.set_id(x, 64, z, planks);
            }
        }
        let candle = w.palette.get_or_insert("white_candle[candles=3,lit=true]");
        let pot = w.palette.get_or_insert("flower_pot");

        w.set_id(0, 65, 0, bot_id);
        w.set_id(0, 66, 0, candle); // floating 0.5 blocks above bottom slab!
        w.set_id(1, 65, 0, bot_id);
        w.set_id(1, 66, 0, pot); // floating 0.5 blocks above bottom slab!
        w.set_id(2, 65, 0, top_canon_id);
        w.set_id(2, 66, 0, candle); // flush on top slab -> valid!
        w.set_id(3, 65, 0, top_canon_id);
        w.set_id(3, 66, 0, pot); // flush on top slab -> valid!

        let (rep, _) = op_inspect_region(
            &mut w,
            &json!({"mode": "audit_micro", "bounds": [-2, 64, -2, 4, 68, 2]}),
        )
        .unwrap();
        let bad = rep["unsupported_decor"].as_array().unwrap();
        assert_eq!(
            bad.len(),
            2,
            "Exactly the 2 decor blocks above SlabBottom must be flagged (top slabs must pass): {}",
            rep
        );
        assert!(bad.iter().any(|e| e["pos"] == json!([0, 66, 0])));
        assert!(bad.iter().any(|e| e["pos"] == json!([1, 66, 0])));
    }
}
