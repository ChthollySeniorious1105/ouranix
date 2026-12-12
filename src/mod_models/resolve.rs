use super::*;

pub(super) fn parse_vec3_16(arr: Option<&Value>, default: [f32; 3]) -> [f32; 3] {
    let Some(a) = arr.and_then(|v| v.as_array()) else {
        return default;
    };
    if a.len() < 3 {
        return default;
    }
    let f = |i: usize| a[i].as_f64().unwrap_or(default[i] as f64 * 16.0) as f32 / 16.0;
    [f(0), f(1), f(2)]
}

pub(super) fn deref_tex(
    merged: &HashMap<String, String>,
    raw: &str,
    default_ns: &str,
) -> Option<String> {
    let mut cur = raw.trim().to_string();
    for _ in 0..8 {
        if let Some(alias) = cur.strip_prefix('#') {
            cur = merged.get(alias)?.clone();
        } else {
            break;
        }
    }
    if cur.is_empty() || cur.starts_with('#') {
        return None;
    }
    let (tns, tp) = normalize_res_loc(&cur, default_ns);
    Some(format!("{}:{}", tns, tp))
}

pub(super) fn parse_elements_array(
    arr: &[Value],
    merged_tex: &HashMap<String, String>,
    default_ns: &str,
) -> Vec<RawElement> {
    let mut out = Vec::with_capacity(arr.len());
    for el in arr {
        let Some(obj) = el.as_object() else { continue };
        let mut from = parse_vec3_16(obj.get("from"), [0.0, 0.0, 0.0]);
        let mut to = parse_vec3_16(obj.get("to"), [1.0, 1.0, 1.0]);
        for a in 0..3 {
            from[a] = from[a].clamp(-1.5, 2.5);
            to[a] = to[a].clamp(-1.5, 2.5);
            // Preserve `from[a] > to[a]` inversion verbatim (Minecraft / Blockbench inside-out shells like lampshades & CRT recesses)!
        }

        let rot = obj
            .get("rotation")
            .and_then(|rv| rv.as_object())
            .and_then(|ro| {
                let angle_deg = ro.get("angle").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
                if angle_deg.abs() < 1e-3 {
                    return None;
                }
                let axis = match ro.get("axis").and_then(|v| v.as_str()).unwrap_or("y") {
                    "x" | "X" => 0u8,
                    "z" | "Z" => 2u8,
                    _ => 1u8,
                };
                let origin = parse_vec3_16(ro.get("origin"), [0.5, 0.5, 0.5]);
                let rescale = ro.get("rescale").and_then(|v| v.as_bool()).unwrap_or(false);
                Some(RawElemRot {
                    origin,
                    axis,
                    angle_deg,
                    rescale,
                })
            });

        let mut faces: [Option<RawFace>; 6] = [None, None, None, None, None, None];
        let mut any_face = false;
        if let Some(fobj) = obj.get("faces").and_then(|v| v.as_object()) {
            for (fname, fval) in fobj {
                let Some(fidx) = face_name_to_idx(fname) else {
                    continue;
                };
                let Some(fo) = fval.as_object() else { continue };
                let raw_tex = fo.get("texture").and_then(|v| v.as_str()).unwrap_or("");
                let Some(tex_key) = deref_tex(merged_tex, raw_tex, default_ns) else {
                    continue;
                };
                let uv = if let Some(uarr) = fo.get("uv").and_then(|v| v.as_array()) {
                    if uarr.len() >= 4 {
                        [
                            (uarr[0].as_f64().unwrap_or(0.0) as f32 / 16.0).clamp(0.0, 1.0),
                            (uarr[1].as_f64().unwrap_or(0.0) as f32 / 16.0).clamp(0.0, 1.0),
                            (uarr[2].as_f64().unwrap_or(16.0) as f32 / 16.0).clamp(0.0, 1.0),
                            (uarr[3].as_f64().unwrap_or(16.0) as f32 / 16.0).clamp(0.0, 1.0),
                        ]
                    } else {
                        default_face_uv(fidx, from, to)
                    }
                } else {
                    default_face_uv(fidx, from, to)
                };
                let rot_deg = fo.get("rotation").and_then(|v| v.as_i64()).unwrap_or(0);
                let uv_rot = (((rot_deg / 90) % 4 + 4) % 4) as u8;
                let tint = fo
                    .get("tintindex")
                    .and_then(|v| v.as_i64())
                    .is_some_and(|t| t >= 0);
                let cullface = fo
                    .get("cullface")
                    .and_then(|v| v.as_str())
                    .and_then(face_name_to_idx)
                    .map(|i| i as u8);
                faces[fidx] = Some(RawFace {
                    tex_key,
                    uv,
                    uv_rot,
                    tint,
                    cullface,
                });
                any_face = true;
            }
        }
        if any_face {
            out.push(RawElement {
                from,
                to,
                rot,
                faces,
            });
        }
    }
    out
}

pub(super) fn make_box_el(
    from16: [f32; 3],
    to16: [f32; 3],
    rot: Option<RawElemRot>,
    tex_keys: [Option<(&str, bool)>; 6],
    merged_tex: &HashMap<String, String>,
    default_ns: &str,
) -> Option<RawElement> {
    let from = [from16[0] / 16.0, from16[1] / 16.0, from16[2] / 16.0];
    let to = [to16[0] / 16.0, to16[1] / 16.0, to16[2] / 16.0];
    let mut faces: [Option<RawFace>; 6] = [None, None, None, None, None, None];
    let mut any = false;
    for (fidx, spec) in tex_keys.iter().enumerate() {
        let Some((alias, tint)) = spec else { continue };
        let resolved = deref_tex(merged_tex, alias, default_ns).or_else(|| {
            // Fallback to common alias keys if template uses #all or #texture
            for fb in [
                "#all", "#texture", "#side", "#top", "#wall", "#planks", "#wool", "#pane",
                "#lantern",
            ] {
                if let Some(r) = deref_tex(merged_tex, fb, default_ns) {
                    return Some(r);
                }
            }
            None
        });
        let Some(tex_key) = resolved else { continue };
        faces[fidx] = Some(RawFace {
            tex_key,
            uv: default_face_uv(fidx, from, to),
            uv_rot: 0,
            tint: *tint,
            cullface: None,
        });
        any = true;
    }
    if any {
        Some(RawElement {
            from,
            to,
            rot,
            faces,
        })
    } else {
        None
    }
}

/// Synthesize authentic vanilla parent template `elements` when a mod model inherits `minecraft:block/*`
/// without declaring its own `"elements"` array!
pub(super) fn synthesize_vanilla_parent_elements(
    vanilla_parent: &str,
    merged_tex: &HashMap<String, String>,
    default_ns: &str,
) -> Option<Vec<RawElement>> {
    let p = vanilla_parent
        .strip_prefix("minecraft:")
        .unwrap_or(vanilla_parent)
        .strip_prefix("block/")
        .unwrap_or(vanilla_parent);

    let all6 = |k: &'static str, tint: bool| [Some((k, tint)); 6];
    let mut els: Vec<RawElement> = Vec::new();
    let mut push =
        |from: [f32; 3], to: [f32; 3], rot: Option<RawElemRot>, tk: [Option<(&str, bool)>; 6]| {
            if let Some(e) = make_box_el(from, to, rot, tk, merged_tex, default_ns) {
                els.push(e);
            }
        };

    match p {
        "cube_all" | "cube_mirrored_all" | "leaves" => {
            let tint = p == "leaves";
            push(
                [0.0, 0.0, 0.0],
                [16.0, 16.0, 16.0],
                None,
                all6("#all", tint),
            );
        }
        "cube_column" | "cube_column_horizontal" => {
            push(
                [0.0, 0.0, 0.0],
                [16.0, 16.0, 16.0],
                None,
                [
                    Some(("#end", false)),
                    Some(("#end", false)),
                    Some(("#side", false)),
                    Some(("#side", false)),
                    Some(("#side", false)),
                    Some(("#side", false)),
                ],
            );
        }
        "cube_bottom_top" => {
            push(
                [0.0, 0.0, 0.0],
                [16.0, 16.0, 16.0],
                None,
                [
                    Some(("#top", false)),
                    Some(("#bottom", false)),
                    Some(("#side", false)),
                    Some(("#side", false)),
                    Some(("#side", false)),
                    Some(("#side", false)),
                ],
            );
        }
        "orientable" | "orientable_with_bottom" | "orientable_vertical" => {
            let bot = if merged_tex.contains_key("bottom") {
                "#bottom"
            } else {
                "#top"
            };
            let up = if p == "orientable_vertical" {
                "#front"
            } else {
                "#top"
            };
            let north = if p == "orientable_vertical" {
                "#side"
            } else {
                "#front"
            };
            push(
                [0.0, 0.0, 0.0],
                [16.0, 16.0, 16.0],
                None,
                [
                    Some((up, false)),
                    Some((bot, false)),
                    Some(("#side", false)),
                    Some(("#side", false)),
                    Some(("#side", false)),
                    Some((north, false)),
                ],
            );
        }
        "cube" | "cube_directional" | "cube_mirrored" => {
            push(
                [0.0, 0.0, 0.0],
                [16.0, 16.0, 16.0],
                None,
                [
                    Some(("#up", false)),
                    Some(("#down", false)),
                    Some(("#east", false)),
                    Some(("#west", false)),
                    Some(("#south", false)),
                    Some(("#north", false)),
                ],
            );
        }
        "slab" => {
            push(
                [0.0, 0.0, 0.0],
                [16.0, 8.0, 16.0],
                None,
                [
                    Some(("#top", false)),
                    Some(("#bottom", false)),
                    Some(("#side", false)),
                    Some(("#side", false)),
                    Some(("#side", false)),
                    Some(("#side", false)),
                ],
            );
        }
        "slab_top" => {
            push(
                [0.0, 8.0, 0.0],
                [16.0, 16.0, 16.0],
                None,
                [
                    Some(("#top", false)),
                    Some(("#bottom", false)),
                    Some(("#side", false)),
                    Some(("#side", false)),
                    Some(("#side", false)),
                    Some(("#side", false)),
                ],
            );
        }
        "stairs" => {
            let tk = [
                Some(("#top", false)),
                Some(("#bottom", false)),
                Some(("#side", false)),
                Some(("#side", false)),
                Some(("#side", false)),
                Some(("#side", false)),
            ];
            push([0.0, 0.0, 0.0], [16.0, 8.0, 16.0], None, tk);
            push([8.0, 8.0, 0.0], [16.0, 16.0, 16.0], None, tk);
        }
        "outer_stairs" => {
            let tk = [
                Some(("#top", false)),
                Some(("#bottom", false)),
                Some(("#side", false)),
                Some(("#side", false)),
                Some(("#side", false)),
                Some(("#side", false)),
            ];
            push([0.0, 0.0, 0.0], [16.0, 8.0, 16.0], None, tk);
            push([8.0, 8.0, 8.0], [16.0, 16.0, 16.0], None, tk);
        }
        "inner_stairs" => {
            let tk = [
                Some(("#top", false)),
                Some(("#bottom", false)),
                Some(("#side", false)),
                Some(("#side", false)),
                Some(("#side", false)),
                Some(("#side", false)),
            ];
            push([0.0, 0.0, 0.0], [16.0, 8.0, 16.0], None, tk);
            push([8.0, 8.0, 0.0], [16.0, 16.0, 16.0], None, tk);
            push([0.0, 8.0, 8.0], [8.0, 16.0, 16.0], None, tk);
        }
        "cross" | "tinted_cross" => {
            let tint = p == "tinted_cross";
            let r1 = Some(RawElemRot {
                origin: [0.5, 0.5, 0.5],
                axis: 1,
                angle_deg: 45.0,
                rescale: true,
            });
            let r2 = Some(RawElemRot {
                origin: [0.5, 0.5, 0.5],
                axis: 1,
                angle_deg: -45.0,
                rescale: true,
            });
            push(
                [0.8, 0.0, 8.0],
                [15.2, 16.0, 8.0],
                r1,
                [
                    None,
                    None,
                    None,
                    None,
                    Some(("#cross", tint)),
                    Some(("#cross", tint)),
                ],
            );
            push(
                [0.8, 0.0, 8.0],
                [15.2, 16.0, 8.0],
                r2,
                [
                    None,
                    None,
                    None,
                    None,
                    Some(("#cross", tint)),
                    Some(("#cross", tint)),
                ],
            );
        }
        "carpet" => {
            push(
                [0.0, 0.0, 0.0],
                [16.0, 1.0, 16.0],
                None,
                all6("#wool", false),
            );
        }
        "pressure_plate_up" => {
            push(
                [1.0, 0.0, 1.0],
                [15.0, 1.0, 15.0],
                None,
                all6("#texture", false),
            );
        }
        "pressure_plate_down" => {
            push(
                [1.0, 0.0, 1.0],
                [15.0, 0.5, 15.0],
                None,
                all6("#texture", false),
            );
        }
        "fence_post" => {
            push(
                [6.0, 0.0, 6.0],
                [10.0, 16.0, 10.0],
                None,
                all6("#texture", false),
            );
        }
        "fence_side" => {
            push(
                [7.0, 12.0, 0.0],
                [9.0, 15.0, 9.0],
                None,
                all6("#texture", false),
            );
            push(
                [7.0, 6.0, 0.0],
                [9.0, 9.0, 9.0],
                None,
                all6("#texture", false),
            );
        }
        "template_wall_post" => {
            push(
                [4.0, 0.0, 4.0],
                [12.0, 16.0, 12.0],
                None,
                all6("#wall", false),
            );
        }
        "template_wall_side" => {
            push(
                [5.0, 0.0, 0.0],
                [11.0, 14.0, 8.0],
                None,
                all6("#wall", false),
            );
        }
        "template_wall_side_tall" => {
            push(
                [5.0, 0.0, 0.0],
                [11.0, 16.0, 8.0],
                None,
                all6("#wall", false),
            );
        }
        "template_glass_pane_post" => {
            push(
                [7.0, 0.0, 7.0],
                [9.0, 16.0, 9.0],
                None,
                all6("#edge", false),
            );
        }
        "template_glass_pane_side" => {
            push(
                [7.0, 0.0, 0.0],
                [9.0, 16.0, 7.0],
                None,
                [
                    Some(("#edge", false)),
                    Some(("#edge", false)),
                    Some(("#pane", false)),
                    Some(("#pane", false)),
                    Some(("#edge", false)),
                    Some(("#edge", false)),
                ],
            );
        }
        "template_glass_pane_side_alt" => {
            push(
                [7.0, 0.0, 9.0],
                [9.0, 16.0, 16.0],
                None,
                [
                    Some(("#edge", false)),
                    Some(("#edge", false)),
                    Some(("#pane", false)),
                    Some(("#pane", false)),
                    Some(("#edge", false)),
                    Some(("#edge", false)),
                ],
            );
        }
        "template_glass_pane_noside" | "template_glass_pane_noside_alt" => {
            return Some(Vec::new()); // Intentionally empty edge cap
        }
        "template_trapdoor_bottom" | "template_orientable_trapdoor_bottom" => {
            push(
                [0.0, 0.0, 0.0],
                [16.0, 3.0, 16.0],
                None,
                all6("#texture", false),
            );
        }
        "template_trapdoor_top" | "template_orientable_trapdoor_top" => {
            push(
                [0.0, 13.0, 0.0],
                [16.0, 16.0, 16.0],
                None,
                all6("#texture", false),
            );
        }
        "template_trapdoor_open" | "template_orientable_trapdoor_open" => {
            push(
                [0.0, 0.0, 13.0],
                [16.0, 16.0, 16.0],
                None,
                all6("#texture", false),
            );
        }
        "door_bottom_left"
        | "door_bottom_right"
        | "door_bottom_left_open"
        | "door_bottom_right_open" => {
            push(
                [0.0, 0.0, 0.0],
                [3.0, 16.0, 16.0],
                None,
                all6("#bottom", false),
            );
        }
        "door_top_left" | "door_top_right" | "door_top_left_open" | "door_top_right_open" => {
            push(
                [0.0, 0.0, 0.0],
                [3.0, 16.0, 16.0],
                None,
                all6("#top", false),
            );
        }
        "template_lantern" => {
            push(
                [5.0, 0.0, 5.0],
                [11.0, 7.0, 11.0],
                None,
                all6("#lantern", false),
            );
            push(
                [6.0, 7.0, 6.0],
                [10.0, 9.0, 10.0],
                None,
                all6("#lantern", false),
            );
        }
        "template_hanging_lantern" => {
            push(
                [5.0, 1.0, 5.0],
                [11.0, 8.0, 11.0],
                None,
                all6("#lantern", false),
            );
            push(
                [6.0, 8.0, 6.0],
                [10.0, 10.0, 10.0],
                None,
                all6("#lantern", false),
            );
            push(
                [7.0, 10.0, 7.0],
                [9.0, 16.0, 9.0],
                None,
                all6("#lantern", false),
            );
        }
        "template_torch" => {
            push(
                [7.0, 0.0, 7.0],
                [9.0, 10.0, 9.0],
                None,
                all6("#torch", false),
            );
        }
        "template_torch_wall" => {
            let r = Some(RawElemRot {
                origin: [0.0, 3.5 / 16.0, 0.5],
                axis: 2,
                angle_deg: -22.5,
                rescale: false,
            });
            push([-1.0, 3.5, 7.0], [1.0, 13.5, 9.0], r, all6("#torch", false));
        }
        "button" => {
            push(
                [5.0, 0.0, 6.0],
                [11.0, 2.0, 10.0],
                None,
                all6("#texture", false),
            );
        }
        "button_pressed" => {
            push(
                [5.0, 0.0, 6.0],
                [11.0, 1.0, 10.0],
                None,
                all6("#texture", false),
            );
        }
        "template_fence_gate" | "template_fence_gate_wall" => {
            let dy = if p.ends_with("wall") { -3.0 } else { 0.0 };
            push(
                [0.0, 5.0 + dy, 7.0],
                [2.0, 16.0 + dy, 9.0],
                None,
                all6("#texture", false),
            );
            push(
                [14.0, 5.0 + dy, 7.0],
                [16.0, 16.0 + dy, 9.0],
                None,
                all6("#texture", false),
            );
            push(
                [2.0, 6.0 + dy, 7.0],
                [14.0, 15.0 + dy, 9.0],
                None,
                all6("#texture", false),
            );
        }
        "template_fence_gate_open" | "template_fence_gate_wall_open" => {
            let dy = if p.contains("wall") { -3.0 } else { 0.0 };
            push(
                [0.0, 5.0 + dy, 7.0],
                [2.0, 16.0 + dy, 9.0],
                None,
                all6("#texture", false),
            );
            push(
                [14.0, 5.0 + dy, 7.0],
                [16.0, 16.0 + dy, 9.0],
                None,
                all6("#texture", false),
            );
            push(
                [0.0, 6.0 + dy, 9.0],
                [2.0, 15.0 + dy, 15.0],
                None,
                all6("#texture", false),
            );
            push(
                [14.0, 6.0 + dy, 9.0],
                [16.0, 15.0 + dy, 15.0],
                None,
                all6("#texture", false),
            );
        }
        _ => return None,
    }

    if els.is_empty() { None } else { Some(els) }
}

/// Resolve a model's full `parent` chain (and Forge/NeoForge `composite` children) into `RawModel`.
/// Returns `None` if the model uses an unsupported custom binary/code loader without JSON `elements`.
pub fn resolve_raw_model(
    start_ns: &str,
    start_path: &str,
    model_files: &HashMap<String, Value>,
) -> Option<RawModel> {
    let mut merged_tex: HashMap<String, String> = HashMap::new();
    let mut visited: HashSet<String> = HashSet::new();
    let mut cur_key = format!("{}:{}", start_ns, start_path);
    let mut elements_json: Option<Vec<Value>> = None;
    let mut vanilla_parent: Option<String> = None;
    let mut composite_children: Vec<Value> = Vec::new();

    for _ in 0..12 {
        if !visited.insert(cur_key.clone()) {
            break;
        }
        let Some(mval) = model_files.get(&cur_key) else {
            break;
        };

        // Check custom loaders: expand Forge/NeoForge composite children, accept `framework:open_model` (`components`),
        // and reject opaque binary loaders without JSON `elements`/`components`.
        let model_elem_arr = mval
            .get("elements")
            .and_then(|v| v.as_array())
            .or_else(|| mval.get("components").and_then(|v| v.as_array()));
        if let Some(ldr) = mval.get("loader").and_then(|v| v.as_str()) {
            if ldr.contains("composite") {
                if let Some(children) = mval.get("children").and_then(|v| v.as_object()) {
                    for child in children.values() {
                        composite_children.push(child.clone());
                    }
                }
            } else if model_elem_arr.is_none() {
                return None;
            }
        }

        if let Some(txs) = mval.get("textures").and_then(|v| v.as_object()) {
            for (k, v) in txs {
                if let Some(vs) = v.as_str() {
                    merged_tex
                        .entry(k.clone())
                        .or_insert_with(|| vs.to_string());
                }
            }
        }
        if elements_json.is_none()
            && let Some(arr) = model_elem_arr
        {
            elements_json = Some(arr.clone());
        }
        match mval.get("parent").and_then(|v| v.as_str()) {
            Some(par) => {
                let par_tr = par.trim();
                let (pns, pp) = if par_tr.contains(':') {
                    normalize_res_loc(par_tr, start_ns)
                } else {
                    let mod_cand = format!("{}:{}", start_ns, par_tr.to_lowercase());
                    if model_files.contains_key(&mod_cand) {
                        (start_ns.to_lowercase(), par_tr.to_lowercase())
                    } else {
                        ("minecraft".to_string(), par_tr.to_lowercase())
                    }
                };
                if pns == "minecraft" {
                    vanilla_parent = Some(format!("minecraft:{}", pp));
                    break;
                }
                cur_key = format!("{}:{}", pns, pp);
            }
            None => break,
        }
    }

    let mut all_elements: Vec<RawElement> = Vec::new();
    if let Some(arr) = elements_json {
        all_elements.extend(parse_elements_array(&arr, &merged_tex, start_ns));
    } else if !composite_children.is_empty() {
        for child in &composite_children {
            let mut child_tex = merged_tex.clone();
            if let Some(txs) = child.get("textures").and_then(|v| v.as_object()) {
                for (k, v) in txs {
                    if let Some(vs) = v.as_str() {
                        child_tex.insert(k.clone(), vs.to_string());
                    }
                }
            }
            if let Some(arr) = child
                .get("elements")
                .and_then(|v| v.as_array())
                .or_else(|| child.get("components").and_then(|v| v.as_array()))
            {
                all_elements.extend(parse_elements_array(arr, &child_tex, start_ns));
            } else if let Some(par) = child.get("parent").and_then(|v| v.as_str()) {
                let par_tr = par.trim();
                let (pns, pp) = if par_tr.contains(':') {
                    normalize_res_loc(par_tr, start_ns)
                } else {
                    let mod_cand = format!("{}:{}", start_ns, par_tr.to_lowercase());
                    if model_files.contains_key(&mod_cand) {
                        (start_ns.to_lowercase(), par_tr.to_lowercase())
                    } else {
                        ("minecraft".to_string(), par_tr.to_lowercase())
                    }
                };
                if pns == "minecraft" {
                    if let Some(syn) = synthesize_vanilla_parent_elements(&pp, &child_tex, start_ns)
                    {
                        all_elements.extend(syn);
                    }
                } else if let Some(mut sub) =
                    resolve_raw_model_with_overrides(&pns, &pp, model_files, &child_tex)
                {
                    all_elements.append(&mut sub.elements);
                }
            }
        }
    } else if let Some(ref vp) = vanilla_parent
        && let Some(syn) = synthesize_vanilla_parent_elements(vp, &merged_tex, start_ns)
    {
        all_elements.extend(syn);
    }

    if all_elements.is_empty()
        && !matches!(vanilla_parent.as_deref(), Some(s) if s.contains("noside"))
    {
        return None;
    }

    // Safety cap: if an ultra-dense model has > MAX_BAKED_BOXES_PER_BLOCK elements, keep the largest surface-area ones
    if all_elements.len() > MAX_BAKED_BOXES_PER_BLOCK {
        all_elements.sort_by(|a, b| {
            let area = |e: &RawElement| {
                let dx = (e.to[0] - e.from[0]).abs();
                let dy = (e.to[1] - e.from[1]).abs();
                let dz = (e.to[2] - e.from[2]).abs();
                dx * dy + dy * dz + dx * dz
            };
            area(b)
                .partial_cmp(&area(a))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        all_elements.truncate(MAX_BAKED_BOXES_PER_BLOCK);
    }

    Some(RawModel {
        elements: all_elements,
    })
}

pub(super) fn resolve_raw_model_with_overrides(
    start_ns: &str,
    start_path: &str,
    model_files: &HashMap<String, Value>,
    override_tex: &HashMap<String, String>,
) -> Option<RawModel> {
    let mut merged_tex = override_tex.clone();
    let mut visited: HashSet<String> = HashSet::new();
    let mut cur_key = format!("{}:{}", start_ns, start_path);
    let mut elements_json: Option<Vec<Value>> = None;
    let mut vanilla_parent: Option<String> = None;

    for _ in 0..10 {
        if !visited.insert(cur_key.clone()) {
            break;
        }
        let Some(mval) = model_files.get(&cur_key) else {
            break;
        };
        if let Some(txs) = mval.get("textures").and_then(|v| v.as_object()) {
            for (k, v) in txs {
                if let Some(vs) = v.as_str() {
                    merged_tex
                        .entry(k.clone())
                        .or_insert_with(|| vs.to_string());
                }
            }
        }
        if elements_json.is_none()
            && let Some(arr) = mval
                .get("elements")
                .and_then(|v| v.as_array())
                .or_else(|| mval.get("components").and_then(|v| v.as_array()))
        {
            elements_json = Some(arr.clone());
        }
        match mval.get("parent").and_then(|v| v.as_str()) {
            Some(par) => {
                let par_tr = par.trim();
                let (pns, pp) = if par_tr.contains(':') {
                    normalize_res_loc(par_tr, start_ns)
                } else {
                    let mod_cand = format!("{}:{}", start_ns, par_tr.to_lowercase());
                    if model_files.contains_key(&mod_cand) {
                        (start_ns.to_lowercase(), par_tr.to_lowercase())
                    } else {
                        ("minecraft".to_string(), par_tr.to_lowercase())
                    }
                };
                if pns == "minecraft" {
                    vanilla_parent = Some(format!("minecraft:{}", pp));
                    break;
                }
                cur_key = format!("{}:{}", pns, pp);
            }
            None => break,
        }
    }

    let els = if let Some(arr) = elements_json {
        parse_elements_array(&arr, &merged_tex, start_ns)
    } else if let Some(ref vp) = vanilla_parent {
        synthesize_vanilla_parent_elements(vp, &merged_tex, start_ns).unwrap_or_default()
    } else {
        Vec::new()
    };
    if els.is_empty() {
        None
    } else {
        Some(RawModel { elements: els })
    }
}

/// Detect whether a compiled model is a simple uniform unrotated [0,1]^3 full cube
/// (eligible for Pass 1 Greedy Meshing fast path!).
pub fn check_uniform_full_cube(elements: &[CompiledElement]) -> bool {
    if elements.len() != 1 {
        return false;
    }
    let e = &elements[0];
    if e.rot.is_some() {
        return false;
    }
    let eq = |a: f32, b: f32| (a - b).abs() < 1e-3;
    if !(eq(e.from[0], 0.0)
        && eq(e.from[1], 0.0)
        && eq(e.from[2], 0.0)
        && eq(e.to[0], 1.0)
        && eq(e.to[1], 1.0)
        && eq(e.to[2], 1.0))
    {
        return false;
    }
    // All 6 faces must exist, untinted, unrotated UV, full [0,0,1,1], and all 4 side faces share one tile
    let mut side_tile: Option<u16> = None;
    for (fidx, fopt) in e.faces.iter().enumerate() {
        let Some(f) = fopt else { return false };
        if f.uv_rot != 0 || f.tint {
            return false;
        }
        if !(eq(f.uv[0], 0.0) && eq(f.uv[1], 0.0) && eq(f.uv[2], 1.0) && eq(f.uv[3], 1.0)) {
            return false;
        }
        if fidx >= 2 {
            if let Some(st) = side_tile {
                if st != f.tile {
                    return false;
                }
            } else {
                side_tile = Some(f.tile);
            }
        }
    }
    true
}
