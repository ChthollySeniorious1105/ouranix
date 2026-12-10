use super::*;

// ============================================================================
// Lossless Block Entity, Display Entity & Biome Import Helpers (MC 1.20.1–1.21.11)
// ============================================================================
pub(super) fn decode_nbt_text(val: &NbtVal) -> (String, Option<String>, bool) {
    match val {
        NbtVal::String(s) => {
            let trimmed = s.trim();
            if trimmed.starts_with('{') && trimmed.ends_with('}') {
                if let Ok(jv) = serde_json::from_str::<serde_json::Value>(trimmed) {
                    let txt = jv
                        .get("text")
                        .and_then(|x| x.as_str())
                        .unwrap_or("")
                        .to_string();
                    let col = jv
                        .get("color")
                        .and_then(|x| x.as_str())
                        .map(|x| x.to_string());
                    let bold = jv.get("bold").and_then(|x| x.as_bool()).unwrap_or(false);
                    return (txt, col, bold);
                }
            } else if trimmed.starts_with('"')
                && trimmed.ends_with('"')
                && trimmed.len() >= 2
                && let Ok(unq) = serde_json::from_str::<String>(trimmed)
            {
                return (unq, None, false);
            }
            (s.clone(), None, false)
        }
        NbtVal::Compound(c) => {
            let txt = c
                .get("text")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let col = c
                .get("color")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let bold = c.get("bold").and_then(|v| v.as_i32()).unwrap_or(0) != 0;
            (txt, col, bold)
        }
        _ => (String::new(), None, false),
    }
}

pub(super) fn legacy_banner_code_to_pattern(code: &str) -> String {
    match code {
        "bs" => "stripe_bottom",
        "ts" => "stripe_top",
        "ls" => "stripe_left",
        "rs" => "stripe_right",
        "cs" => "stripe_center",
        "ms" => "stripe_middle",
        "drs" => "stripe_downright",
        "dls" => "stripe_downleft",
        "ss" => "small_stripes",
        "cr" => "cross",
        "sc" => "straight_cross",
        "ld" => "diagonal_left",
        "rd" => "diagonal_right",
        "lud" => "diagonal_up_left",
        "rud" => "diagonal_up_right",
        "vh" => "half_vertical",
        "vhr" => "half_vertical_right",
        "hh" => "half_horizontal",
        "hhb" => "half_horizontal_bottom",
        "bl" => "square_bottom_left",
        "br" => "square_bottom_right",
        "tl" => "square_top_left",
        "tr" => "square_top_right",
        "bt" => "triangle_bottom",
        "tt" => "triangle_top",
        "bts" => "triangles_bottom",
        "tts" => "triangles_top",
        "mc" => "circle",
        "mr" => "rhombus",
        "bo" => "border",
        "cbo" => "curly_border",
        "bri" => "bricks",
        "gra" => "gradient",
        "gru" => "gradient_up",
        "cre" => "creeper",
        "sku" => "skull",
        "flo" => "flower",
        "moj" => "mojang",
        "glb" => "globe",
        "pig" => "piglin",
        other => other,
    }
    .to_string()
}

pub(super) fn nbt_val_to_raw(v: &NbtVal) -> RawNbtValue {
    match v {
        NbtVal::Byte(x) => RawNbtValue::Byte(*x),
        NbtVal::Short(x) => RawNbtValue::Short(*x),
        NbtVal::Int(x) => RawNbtValue::Int(*x),
        NbtVal::Long(x) => RawNbtValue::Long(*x),
        NbtVal::Float(x) => RawNbtValue::Float(*x),
        NbtVal::Double(x) => RawNbtValue::Double(*x),
        NbtVal::ByteArray(b) => RawNbtValue::ByteArray(b.clone()),
        NbtVal::String(s) => RawNbtValue::String(s.clone()),
        NbtVal::List(et, items) => {
            RawNbtValue::List(*et, items.iter().map(nbt_val_to_raw).collect())
        }
        NbtVal::Compound(map) => {
            let mut out = BTreeMap::new();
            for (k, val) in map {
                out.insert(k.clone(), nbt_val_to_raw(val));
            }
            RawNbtValue::Compound(out)
        }
        NbtVal::IntArray(a) => RawNbtValue::IntArray(a.clone()),
        NbtVal::LongArray(a) => RawNbtValue::LongArray(a.clone()),
    }
}

pub(super) fn extract_raw_be_fields(
    data: &HashMap<String, NbtVal>,
) -> BTreeMap<String, RawNbtValue> {
    let mut out = BTreeMap::new();
    for (k, v) in data {
        if matches!(
            k.as_str(),
            "x" | "y" | "z" | "id" | "Id" | "Pos" | "keepPacked"
        ) {
            continue;
        }
        out.insert(k.clone(), nbt_val_to_raw(v));
    }
    out
}

/// Transform Create / Copycats+ inner `Material` blockstates and directional `material_data`
/// sub-part keys (compass faces, octant corners like `top_north_east`, and `left`/`right` halves)
/// whenever a schematic is mirrored or rotated on import!
pub(super) fn transform_copycat_data(
    be: &mut BlockEntityData,
    turns_cw: i32,
    mirror_x: bool,
    mirror_z: bool,
) {
    let t = turns_cw.rem_euclid(4);
    if t == 0 && !mirror_x && !mirror_z {
        return;
    }
    let Some(ref mut cc) = be.copycat else {
        return;
    };
    if let Some(ref mut mat) = cc.material {
        *mat = transform_block_spec(mat, t, mirror_x, mirror_z);
    }
    if cc.material_data.is_empty() {
        return;
    }
    let flip_handedness = mirror_x ^ mirror_z;
    let map_cardinal = |d: &str| -> &'static str {
        let mut cur = match d {
            "east" if mirror_x => "west",
            "west" if mirror_x => "east",
            other => other,
        };
        cur = match cur {
            "north" if mirror_z => "south",
            "south" if mirror_z => "north",
            other => other,
        };
        for _ in 0..t {
            cur = match cur {
                "north" => "east",
                "east" => "south",
                "south" => "west",
                "west" => "north",
                other => other,
            };
        }
        match cur {
            "north" => "north",
            "east" => "east",
            "south" => "south",
            "west" => "west",
            _ => "",
        }
    };
    let transform_part_key = |key: &str| -> String {
        if matches!(key, "north" | "south" | "east" | "west") {
            return map_cardinal(key).to_string();
        }
        if flip_handedness && matches!(key, "left" | "right") {
            return if key == "left" {
                "right".to_string()
            } else {
                "left".to_string()
            };
        }
        // Copycats+ `copycat_byte` octant keys: `{top|bottom}_{north|south}_{east|west}`
        let parts: Vec<&str> = key.split('_').collect();
        if parts.len() == 3
            && matches!(parts[0], "top" | "bottom")
            && matches!(parts[1], "north" | "south")
            && matches!(parts[2], "east" | "west")
        {
            let a = map_cardinal(parts[1]);
            let b = map_cardinal(parts[2]);
            let ns = if a == "north" || a == "south" { a } else { b };
            let ew = if a == "east" || a == "west" { a } else { b };
            return format!("{}_{}_{}", parts[0], ns, ew);
        }
        key.to_string()
    };

    let old_map = std::mem::take(&mut cc.material_data);
    for (k, mut sub) in old_map {
        sub.material = transform_block_spec(&sub.material, t, mirror_x, mirror_z);
        cc.material_data.insert(transform_part_key(&k), sub);
    }
}

/// Parse a BlockEntity compound into `BlockEntityData`.
/// Returns `(Some(data), is_unknown_raw_passthrough)` so known vanilla/copycat BEs keep structured
/// fields AND unknown/modded/unstructured BEs preserve their full raw NBT losslessly instead of
/// being silently dropped!
pub(super) fn parse_block_entity_fields(
    be_id: &str,
    data: &HashMap<String, NbtVal>,
) -> (Option<BlockEntityData>, bool) {
    let short_id = be_id.strip_prefix("minecraft:").unwrap_or(be_id);
    let custom_name = data
        .get("CustomName")
        .map(|v| decode_nbt_text(v).0)
        .filter(|s| !s.is_empty());

    let mut front_lines = Vec::new();
    let mut back_lines = Vec::new();
    let mut text_color = String::new();
    let mut glowing = false;
    let mut patterns = Vec::new();
    let mut items = Vec::new();
    let mut skull: Option<crate::custom_heads::SkullProfileData> = None;
    let mut align_items_to_bottom = false;
    let mut copycat: Option<crate::world::CopycatData> = None;

    let parse_nbt_state = |comp: &HashMap<String, NbtVal>| -> Option<String> {
        let name = comp.get("Name").and_then(|v| v.as_str())?.trim();
        if name.is_empty() {
            return None;
        }
        if let Some(props) = comp.get("Properties").and_then(|v| v.as_compound()) {
            let mut pairs: Vec<(&String, String)> = props
                .iter()
                .filter_map(|(k, v)| v.as_str().map(|s| (k, s.to_string())))
                .collect();
            pairs.sort_by(|a, b| a.0.cmp(b.0));
            if !pairs.is_empty() {
                let pstr = pairs
                    .into_iter()
                    .map(|(k, v)| format!("{k}={v}"))
                    .collect::<Vec<_>>()
                    .join(",");
                return Some(format!("{name}[{pstr}]"));
            }
        }
        Some(name.to_string())
    };
    let parse_nbt_item = |comp: &HashMap<String, NbtVal>| -> Option<String> {
        comp.get("id")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from)
    };

    match short_id {
        "sign" | "hanging_sign" => {
            if let Some(ft) = data.get("front_text").and_then(|v| v.as_compound()) {
                if let Some(col) = ft.get("color").and_then(|v| v.as_str()) {
                    text_color = col.to_string();
                }
                glowing = ft
                    .get("has_glowing_text")
                    .and_then(|v| v.as_i32())
                    .unwrap_or(0)
                    != 0;
                if let Some(msgs) = ft.get("messages").and_then(|v| v.as_list()) {
                    for m in msgs.iter().take(4) {
                        front_lines.push(decode_nbt_text(m).0);
                    }
                }
            }
            if let Some(bt) = data.get("back_text").and_then(|v| v.as_compound())
                && let Some(msgs) = bt.get("messages").and_then(|v| v.as_list())
            {
                for m in msgs.iter().take(4) {
                    back_lines.push(decode_nbt_text(m).0);
                }
            }
        }
        "banner" => {
            if let Some(plist) = data.get("patterns").and_then(|v| v.as_list()) {
                for p in plist {
                    if let Some(pc) = p.as_compound() {
                        let pat = pc.get("pattern").and_then(|v| v.as_str()).unwrap_or("");
                        let col = pc.get("color").and_then(|v| v.as_str()).unwrap_or("white");
                        if !pat.is_empty() {
                            patterns.push(BannerPattern {
                                pattern: pat.strip_prefix("minecraft:").unwrap_or(pat).to_string(),
                                color: col.to_string(),
                            });
                        }
                    }
                }
            } else if let Some(plist) = data.get("Patterns").and_then(|v| v.as_list()) {
                for p in plist {
                    if let Some(pc) = p.as_compound() {
                        let pat = pc.get("Pattern").and_then(|v| v.as_str()).unwrap_or("");
                        let col_idx = pc
                            .get("Color")
                            .and_then(|v| v.as_i32())
                            .unwrap_or(0)
                            .clamp(0, 15) as usize;
                        if !pat.is_empty() {
                            patterns.push(BannerPattern {
                                pattern: legacy_banner_code_to_pattern(pat),
                                color: DYE_COLORS[col_idx].to_string(),
                            });
                        }
                    }
                }
            }
        }
        "chest" | "trapped_chest" | "barrel" | "chiseled_bookshelf" | "shelf" => {
            if short_id == "shelf" {
                align_items_to_bottom = data
                    .get("align_items_to_bottom")
                    .and_then(|v| v.as_i32())
                    .unwrap_or(0)
                    != 0;
            }
            if let Some(ilist) = data.get("Items").and_then(|v| v.as_list()) {
                for it in ilist {
                    if let Some(ic) = it.as_compound() {
                        let id = ic.get("id").and_then(|v| v.as_str()).unwrap_or("");
                        let slot = ic.get("Slot").and_then(|v| v.as_i32()).unwrap_or(0) as i8;
                        let count = ic
                            .get("count")
                            .or_else(|| ic.get("Count"))
                            .and_then(|v| v.as_i32())
                            .unwrap_or(1)
                            .max(1);
                        if !id.is_empty() {
                            items.push(SlotItem {
                                slot,
                                id: id.to_string(),
                                count,
                            });
                        }
                    }
                }
            }
        }
        "skull" => {
            let note_block_sound = data
                .get("note_block_sound")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
                .filter(|s| !s.is_empty());
            let mut sp = crate::custom_heads::SkullProfileData {
                note_block_sound,
                ..Default::default()
            };
            if let Some(prof) = data.get("profile").and_then(|v| v.as_compound()) {
                sp.player_name = prof
                    .get("name")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string());
                if let Some(id_arr) = prof.get("id").and_then(|v| v.as_int_array())
                    && id_arr.len() == 4
                {
                    sp.uuid = [id_arr[0], id_arr[1], id_arr[2], id_arr[3]];
                }
                if let Some(props) = prof.get("properties").and_then(|v| v.as_list()) {
                    for pr in props {
                        if let Some(pc) = pr.as_compound()
                            && pc.get("name").and_then(|v| v.as_str()) == Some("textures")
                            && let Some(val) = pc.get("value").and_then(|v| v.as_str())
                        {
                            sp.texture_value = Some(val.to_string());
                        }
                    }
                }
            } else if let Some(owner) = data.get("SkullOwner").and_then(|v| v.as_compound()) {
                sp.player_name = owner
                    .get("Name")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string());
                if let Some(id_arr) = owner.get("Id").and_then(|v| v.as_int_array())
                    && id_arr.len() == 4
                {
                    sp.uuid = [id_arr[0], id_arr[1], id_arr[2], id_arr[3]];
                }
                if let Some(props) = owner.get("Properties").and_then(|v| v.as_compound())
                    && let Some(texs) = props.get("textures").and_then(|v| v.as_list())
                {
                    for t in texs {
                        if let Some(tc) = t.as_compound()
                            && let Some(val) = tc.get("Value").and_then(|v| v.as_str())
                        {
                            sp.texture_value = Some(val.to_string());
                        }
                    }
                }
            }
            if sp.player_name.is_some()
                || sp.texture_value.is_some()
                || sp.uuid != [0, 0, 0, 0]
                || sp.note_block_sound.is_some()
            {
                skull = Some(sp);
            }
        }
        _ => {}
    }

    // Parse Create / Copycats+ sub-voxel material BlockEntities (`create:copycat`,
    // `copycats:copycat`, `copycats:multistate_copycat`, or any BE with `Material` / `material_data`).
    if be_id.contains("copycat")
        || data.contains_key("Material")
        || data.contains_key("material_data")
    {
        let mat = data
            .get("Material")
            .and_then(|v| v.as_compound())
            .and_then(parse_nbt_state);
        let consumed = data
            .get("consumedItem")
            .or_else(|| data.get("Item"))
            .and_then(|v| v.as_compound())
            .and_then(parse_nbt_item);
        let mut mat_data = std::collections::BTreeMap::new();
        if let Some(md) = data.get("material_data").and_then(|v| v.as_compound()) {
            for (part_k, part_v) in md {
                if let Some(pc) = part_v.as_compound()
                    && let Some(pm) = pc
                        .get("material")
                        .or_else(|| pc.get("Material"))
                        .and_then(|v| v.as_compound())
                        .and_then(parse_nbt_state)
                {
                    let ci = pc
                        .get("consumedItem")
                        .or_else(|| pc.get("Item"))
                        .and_then(|v| v.as_compound())
                        .and_then(parse_nbt_item);
                    mat_data.insert(
                        part_k.clone(),
                        crate::world::CopycatSubMaterial {
                            material: pm,
                            consumed_item: ci,
                        },
                    );
                }
            }
        }
        if mat.is_some() || !mat_data.is_empty() || be_id.contains("copycat") {
            copycat = Some(crate::world::CopycatData {
                be_id: be_id.to_string(),
                material: mat,
                consumed_item: consumed,
                material_data: mat_data,
            });
        }
    }

    let is_structured_known = matches!(
        short_id,
        "sign"
            | "hanging_sign"
            | "banner"
            | "chest"
            | "trapped_chest"
            | "barrel"
            | "chiseled_bookshelf"
            | "shelf"
            | "skull"
    ) || copycat.is_some();

    let has_sign_text =
        front_lines.iter().any(|s| !s.is_empty()) || back_lines.iter().any(|s| !s.is_empty());

    // Preserve unknown / modded / unstructured vanilla BlockEntities (e.g. Create machines, AE2 drives,
    // beacons, furnaces, spawners, command blocks) via lossless raw NBT passthrough instead of dropping them!
    if !is_structured_known {
        let raw_fields = extract_raw_be_fields(data);
        let is_modded_id = be_id.contains(':') && !be_id.starts_with("minecraft:");
        if !raw_fields.is_empty() || is_modded_id || custom_name.is_some() {
            let canonical_id = if be_id.contains(':') {
                be_id.to_string()
            } else {
                format!("minecraft:{be_id}")
            };
            return (
                Some(BlockEntityData {
                    kind: short_id.to_string(),
                    front_lines,
                    back_lines,
                    text_color,
                    glowing,
                    patterns,
                    items,
                    custom_name,
                    skull,
                    align_items_to_bottom,
                    copycat,
                    raw_id: Some(canonical_id),
                    raw_nbt: Some(raw_fields),
                }),
                true,
            );
        }
        return (None, false);
    }

    if !has_sign_text
        && patterns.is_empty()
        && items.is_empty()
        && custom_name.is_none()
        && skull.is_none()
        && copycat.is_none()
        && !align_items_to_bottom
    {
        return (None, false);
    }

    (
        Some(BlockEntityData {
            kind: short_id.to_string(),
            front_lines,
            back_lines,
            text_color,
            glowing,
            patterns,
            items,
            custom_name,
            skull,
            align_items_to_bottom,
            copycat,
            raw_id: None,
            raw_nbt: None,
        }),
        false,
    )
}

/// Inverse of `world::euler_to_quat_mc`: convert intrinsic Y->X->Z unit quaternion `[qx, qy, qz, qw]` -> `(yaw_deg, pitch_deg, roll_deg)`.
pub(super) fn quat_to_euler_mc(q: [f32; 4]) -> (f32, f32, f32) {
    let [x, y, z, w] = q;
    let sinp = (2.0 * (w * x - y * z)).clamp(-1.0, 1.0);
    let pitch = sinp.asin();
    let yaw = (2.0 * (w * y + x * z)).atan2(1.0 - 2.0 * (x * x + y * y));
    let roll = (2.0 * (w * z + x * y)).atan2(1.0 - 2.0 * (x * x + z * z));
    (yaw.to_degrees(), pitch.to_degrees(), roll.to_degrees())
}

pub(super) fn parse_display_entity_nbt(
    eid: &str,
    data: &HashMap<String, NbtVal>,
    pos: [f64; 3],
    seq_id: usize,
) -> Option<DisplayEntity> {
    let kind = match eid.strip_prefix("minecraft:").unwrap_or(eid) {
        "block_display" => "block_display",
        "text_display" => "text_display",
        "item_display" => "item_display",
        _ => return None,
    };

    let mut scale = [1.0f32, 1.0, 1.0];
    let mut translation = [0.0f32, 0.0, 0.0];
    let mut yaw = 0.0f32;
    let mut pitch = 0.0f32;
    let mut roll = 0.0f32;

    if let Some(tr) = data.get("transformation").and_then(|v| v.as_compound()) {
        if let Some(sc) = tr.get("scale").and_then(|v| v.as_list())
            && sc.len() >= 3
        {
            scale = [
                sc[0].as_f32().unwrap_or(1.0),
                sc[1].as_f32().unwrap_or(1.0),
                sc[2].as_f32().unwrap_or(1.0),
            ];
        }
        if let Some(tl) = tr.get("translation").and_then(|v| v.as_list())
            && tl.len() >= 3
        {
            translation = [
                tl[0].as_f32().unwrap_or(0.0),
                tl[1].as_f32().unwrap_or(0.0),
                tl[2].as_f32().unwrap_or(0.0),
            ];
        }
        if let Some(lr) = tr.get("left_rotation").and_then(|v| v.as_list())
            && lr.len() >= 4
        {
            let q = [
                lr[0].as_f32().unwrap_or(0.0),
                lr[1].as_f32().unwrap_or(0.0),
                lr[2].as_f32().unwrap_or(0.0),
                lr[3].as_f32().unwrap_or(1.0),
            ];
            let (y_d, p_d, r_d) = quat_to_euler_mc(q);
            yaw = y_d;
            pitch = p_d;
            roll = r_d;
        }
    }

    let billboard = data
        .get("billboard")
        .and_then(|v| v.as_str())
        .unwrap_or("fixed")
        .to_string();
    let bright = data
        .get("brightness")
        .and_then(|v| v.as_compound())
        .is_some();
    let view_range = data
        .get("view_range")
        .and_then(|v| v.as_f32())
        .unwrap_or(2.5);
    let glow_color = data.get("glow_color_override").and_then(|v| v.as_i32());
    let tag = data
        .get("Tags")
        .and_then(|v| v.as_list())
        .and_then(|l| l.first())
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    let mut block_spec = String::new();
    let mut item_id = String::new();
    let mut text = String::new();
    let mut text_color = "white".to_string();
    let mut bold = false;
    let background = data
        .get("background")
        .and_then(|v| v.as_i32())
        .unwrap_or(0x40000000);

    match kind {
        "block_display" => {
            if let Some(bs) = data.get("block_state").and_then(|v| v.as_compound()) {
                block_spec = palette_entry_to_spec(bs);
            }
        }
        "item_display" => {
            if let Some(it) = data.get("item").and_then(|v| v.as_compound()) {
                item_id = it
                    .get("id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
            }
        }
        "text_display" => {
            if let Some(tv) = data.get("text") {
                let (t, c, b) = decode_nbt_text(tv);
                text = t;
                if let Some(col) = c {
                    text_color = col;
                }
                bold = b;
            }
        }
        _ => {}
    }

    Some(DisplayEntity {
        id: format!("imp-de-{}", seq_id),
        kind: kind.to_string(),
        pos,
        scale,
        yaw,
        pitch,
        roll,
        translation,
        block_spec,
        item_id,
        text,
        text_color,
        bold,
        background,
        billboard,
        bright,
        view_range,
        glow_color,
        tag,
    })
}

pub(super) fn rotate_item_frame_facing_cw(facing: u8, turns_cw: i32) -> u8 {
    let mut f = facing;
    for _ in 0..turns_cw.rem_euclid(4) {
        f = match f {
            2 => 5,
            5 => 3,
            3 => 4,
            4 => 2,
            other => other,
        };
    }
    f
}

pub(super) fn rotate_painting_facing_cw(facing: u8, turns_cw: i32) -> u8 {
    ((facing as i32 + turns_cw).rem_euclid(4)) as u8
}

pub(super) fn parse_vanilla_entity_nbt(
    eid: &str,
    data: &HashMap<String, NbtVal>,
    pos: [f64; 3],
    bp_add: Option<[i32; 3]>,
    seq_id: usize,
) -> Option<crate::world::VanillaEntity> {
    let kind = match eid.strip_prefix("minecraft:").unwrap_or(eid) {
        "item_frame" => "item_frame",
        "glow_item_frame" => "glow_item_frame",
        "painting" => "painting",
        "armor_stand" => "armor_stand",
        _ => return None,
    };

    let raw_bp: Option<[i32; 3]> = if let Some(arr) =
        data.get("block_pos").and_then(|v| v.as_int_array())
        && arr.len() >= 3
    {
        Some([arr[0], arr[1], arr[2]])
    } else if let (Some(tx), Some(ty), Some(tz)) = (
        data.get("TileX").and_then(|v| v.as_i32()),
        data.get("TileY").and_then(|v| v.as_i32()),
        data.get("TileZ").and_then(|v| v.as_i32()),
    ) {
        Some([tx, ty, tz])
    } else {
        None
    };
    let block_pos = if kind == "armor_stand" {
        None
    } else if let (Some(bp), Some(add)) = (raw_bp, bp_add) {
        Some([bp[0] + add[0], bp[1] + add[1], bp[2] + add[2]])
    } else {
        Some([
            pos[0].floor() as i32,
            pos[1].floor() as i32,
            pos[2].floor() as i32,
        ])
    };

    let facing = data
        .get("Facing")
        .or_else(|| data.get("facing"))
        .and_then(|v| v.as_i32())
        .unwrap_or(0)
        .clamp(0, 5) as u8;

    let rotation = if let Some(rl) = data.get("Rotation").and_then(|v| v.as_list())
        && rl.len() >= 2
    {
        [rl[0].as_f32().unwrap_or(0.0), rl[1].as_f32().unwrap_or(0.0)]
    } else {
        [0.0, 0.0]
    };

    let mut item_id: Option<String> = None;
    let mut map_id: Option<i32> = None;
    if let Some(ic) = data.get("Item").and_then(|v| v.as_compound()) {
        if let Some(id_s) = ic.get("id").and_then(|v| v.as_str())
            && !id_s.trim().is_empty()
        {
            item_id = Some(id_s.to_string());
        }
        if let Some(comps) = ic.get("components").and_then(|v| v.as_compound()) {
            map_id = comps.get("minecraft:map_id").and_then(|v| v.as_i32());
        }
        if map_id.is_none()
            && let Some(tag) = ic.get("tag").and_then(|v| v.as_compound())
        {
            map_id = tag.get("map").and_then(|v| v.as_i32());
        }
    }
    let item_rotation = data
        .get("ItemRotation")
        .and_then(|v| v.as_i32())
        .unwrap_or(0)
        .rem_euclid(8) as u8;

    let variant = data
        .get("variant")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .filter(|s| !s.is_empty());

    let invisible = data.get("Invisible").and_then(|v| v.as_i32()).unwrap_or(0) != 0;
    let fixed = data.get("Fixed").and_then(|v| v.as_i32()).unwrap_or(0) != 0;
    let small = data.get("Small").and_then(|v| v.as_i32()).unwrap_or(0) != 0;
    let show_arms = data.get("ShowArms").and_then(|v| v.as_i32()).unwrap_or(0) != 0;
    let no_base_plate = data
        .get("NoBasePlate")
        .and_then(|v| v.as_i32())
        .unwrap_or(0)
        != 0;

    let mut equipment: std::collections::BTreeMap<String, String> =
        std::collections::BTreeMap::new();
    if kind == "armor_stand" {
        if let Some(eq) = data.get("equipment").and_then(|v| v.as_compound()) {
            for (slot_k, sv) in eq {
                if let Some(sc) = sv.as_compound()
                    && let Some(id_s) = sc.get("id").and_then(|v| v.as_str())
                    && !id_s.trim().is_empty()
                {
                    equipment.insert(slot_k.clone(), id_s.to_string());
                }
            }
        }
        if equipment.is_empty() {
            if let Some(al) = data.get("ArmorItems").and_then(|v| v.as_list()) {
                for (idx, slot_name) in ["feet", "legs", "chest", "head"].iter().enumerate() {
                    if let Some(sc) = al.get(idx).and_then(|v| v.as_compound())
                        && let Some(id_s) = sc.get("id").and_then(|v| v.as_str())
                        && !id_s.trim().is_empty()
                    {
                        equipment.insert((*slot_name).to_string(), id_s.to_string());
                    }
                }
            }
            if let Some(hl) = data.get("HandItems").and_then(|v| v.as_list()) {
                for (idx, slot_name) in ["mainhand", "offhand"].iter().enumerate() {
                    if let Some(sc) = hl.get(idx).and_then(|v| v.as_compound())
                        && let Some(id_s) = sc.get("id").and_then(|v| v.as_str())
                        && !id_s.trim().is_empty()
                    {
                        equipment.insert((*slot_name).to_string(), id_s.to_string());
                    }
                }
            }
        }
    }

    let tag = data
        .get("Tags")
        .and_then(|v| v.as_list())
        .and_then(|l| l.first())
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    Some(crate::world::VanillaEntity {
        id: format!("imp-ve-{}", seq_id),
        kind: kind.to_string(),
        pos,
        block_pos,
        facing,
        rotation,
        item_id,
        item_rotation,
        map_id,
        variant,
        invisible,
        fixed,
        small,
        show_arms,
        no_base_plate,
        equipment,
        tag,
    })
}

pub(super) fn transform_local_xz_f64(
    x: f64,
    z: f64,
    w: i32,
    d: i32,
    turns_cw: i32,
    mirror_x: bool,
    mirror_z: bool,
) -> (f64, f64) {
    let mx = if mirror_x { w as f64 - x } else { x };
    let mz = if mirror_z { d as f64 - z } else { z };
    match turns_cw.rem_euclid(4) {
        1 => (d as f64 - mz, mx),
        2 => (w as f64 - mx, d as f64 - mz),
        3 => (mz, w as f64 - mx),
        _ => (mx, mz),
    }
}

pub(super) fn apply_section_biomes(
    world: &mut World,
    biomes_c: &HashMap<String, NbtVal>,
    base_x: i32,
    base_z: i32,
    crop: Option<[i32; 4]>,
) {
    let Some(pal_list) = biomes_c.get("palette").and_then(|v| v.as_list()) else {
        return;
    };
    if pal_list.is_empty() {
        return;
    }
    let pal_ids: Vec<u8> = pal_list
        .iter()
        .map(|v| world.get_or_insert_biome(v.as_str().unwrap_or("minecraft:plains")))
        .collect();
    if pal_ids.len() == 1 {
        let bid = pal_ids[0];
        for bz in 0..4 {
            for bx in 0..4 {
                let wx = base_x + bx * 4;
                let wz = base_z + bz * 4;
                if let Some([cmin_x, cmax_x, cmin_z, cmax_z]) = crop
                    && (wx < cmin_x || wx > cmax_x || wz < cmin_z || wz > cmax_z)
                {
                    continue;
                }
                world.set_biome(wx, wz, bid);
            }
        }
        return;
    }
    let Some(data_longs) = biomes_c.get("data").and_then(|v| v.as_long_array()) else {
        return;
    };
    let bits = (usize::BITS - (pal_ids.len() - 1).leading_zeros()).max(1) as usize;
    let mask = (1u64 << bits) - 1;
    let per_long = 64 / bits;
    // Sample horizontal 4x4 layer (by = 0 -> indices 0..16)
    for bz in 0..4usize {
        for bx in 0..4usize {
            let idx = bz * 4 + bx;
            let li = idx / per_long;
            if li >= data_longs.len() {
                continue;
            }
            let bo = (idx % per_long) * bits;
            let pi = (((data_longs[li] as u64) >> bo) & mask) as usize;
            let bid = *pal_ids.get(pi).unwrap_or(&0);
            let wx = base_x + (bx as i32) * 4;
            let wz = base_z + (bz as i32) * 4;
            if let Some([cmin_x, cmax_x, cmin_z, cmax_z]) = crop
                && (wx < cmin_x || wx > cmax_x || wz < cmin_z || wz > cmax_z)
            {
                continue;
            }
            world.set_biome(wx, wz, bid);
        }
    }
}
