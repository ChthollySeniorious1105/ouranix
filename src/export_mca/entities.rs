use super::*;

/// Write authentic MC 1.20.1 / 1.21.1 / 1.21.11 Block Entity custom payload fields!
pub(super) fn write_custom_be_fields(
    b: &mut NbtBuf,
    be_id: &str,
    custom: Option<&crate::world::BlockEntityData>,
    ver: McVersion,
) {
    if let Some(cd) = custom {
        if let Some(ref cname) = cd.custom_name
            && !cname.is_empty()
        {
            if ver.uses_json_text_components() {
                let j = serde_json::to_string(&serde_json::json!({ "text": cname }))
                    .unwrap_or_else(|_| "\"\"".into());
                b.string("CustomName", &j);
            } else {
                b.string("CustomName", cname);
            }
        }
        match be_id {
            "minecraft:sign" | "minecraft:hanging_sign" => {
                let col = if cd.text_color.is_empty() {
                    "black"
                } else {
                    cd.text_color.as_str()
                };
                b.byte("is_waxed", 1);
                let write_line = |buf: &mut NbtBuf, line: &str| {
                    if ver.uses_json_text_components() {
                        let j = serde_json::to_string(&serde_json::json!({ "text": line }))
                            .unwrap_or_else(|_| "\"\"".into());
                        buf.write_str_raw(&j);
                    } else {
                        buf.write_str_raw(line);
                    }
                };
                b.start_compound("front_text");
                b.string("color", col);
                b.byte("has_glowing_text", if cd.glowing { 1 } else { 0 });
                b.start_list("messages", 8, 4);
                for i in 0..4 {
                    let line = cd.front_lines.get(i).map(|s| s.as_str()).unwrap_or("");
                    write_line(b, line);
                }
                b.end_compound();
                b.start_compound("back_text");
                b.string("color", col);
                b.byte("has_glowing_text", if cd.glowing { 1 } else { 0 });
                b.start_list("messages", 8, 4);
                for i in 0..4 {
                    let line = cd.back_lines.get(i).map(|s| s.as_str()).unwrap_or("");
                    write_line(b, line);
                }
                b.end_compound();
            }
            "minecraft:banner" => {
                if ver.uses_legacy_banner_patterns() {
                    b.start_list("Patterns", 10, cd.patterns.len() as i32);
                    for pat in &cd.patterns {
                        b.string("Pattern", legacy_banner_pattern_code(&pat.pattern));
                        b.int("Color", legacy_banner_color_int(&pat.color));
                        b.end_compound();
                    }
                } else {
                    b.start_list("patterns", 10, cd.patterns.len() as i32);
                    for pat in &cd.patterns {
                        let pid = if pat.pattern.contains(':') {
                            pat.pattern.clone()
                        } else {
                            format!("minecraft:{}", pat.pattern)
                        };
                        b.string("pattern", &pid);
                        b.string("color", &pat.color);
                        b.end_compound();
                    }
                }
            }
            "minecraft:chest"
            | "minecraft:trapped_chest"
            | "minecraft:barrel"
            | "minecraft:chiseled_bookshelf"
            | "minecraft:shelf" => {
                b.start_list("Items", 10, cd.items.len() as i32);
                for it in &cd.items {
                    let iid = if it.id.contains(':') {
                        it.id.clone()
                    } else {
                        format!("minecraft:{}", it.id)
                    };
                    b.byte("Slot", it.slot);
                    b.string("id", &iid);
                    if ver.uses_legacy_item_count() {
                        b.byte("Count", it.count.clamp(1, 64) as i8);
                    } else {
                        b.int("count", it.count.max(1));
                    }
                    b.end_compound();
                }
                if be_id == "minecraft:chiseled_bookshelf" {
                    let last = cd.items.last().map(|i| i.slot as i32).unwrap_or(-1);
                    b.int("last_interacted_slot", last);
                } else if be_id == "minecraft:shelf" && cd.align_items_to_bottom {
                    b.byte("align_items_to_bottom", 1);
                }
            }
            "minecraft:beacon" => {
                if let Some(ref raw_map) = cd.raw_nbt
                    && !raw_map.is_empty()
                {
                    for (k, v) in raw_map {
                        if matches!(
                            k.as_str(),
                            "x" | "y" | "z" | "id" | "Id" | "Pos" | "keepPacked"
                        ) {
                            continue;
                        }
                        if k == "CustomName"
                            && cd.custom_name.as_deref().is_some_and(|s| !s.is_empty())
                        {
                            continue;
                        }
                        b.write_raw_nbt_entry(k, v);
                    }
                } else {
                    b.int("Levels", 1);
                }
            }
            "minecraft:skull" => {
                if let Some(ref sk) = cd.skull {
                    if let Some(ref nbs) = sk.note_block_sound
                        && !nbs.is_empty()
                    {
                        b.string("note_block_sound", nbs);
                    }
                    if ver.uses_legacy_item_count() {
                        // MC 1.20.1 authentic `SkullOwner` compound
                        b.start_compound("SkullOwner");
                        if sk.uuid != [0, 0, 0, 0] {
                            b.int_array("Id", &sk.uuid);
                        }
                        if let Some(ref pname) = sk.player_name
                            && !pname.is_empty()
                        {
                            b.string("Name", pname);
                        }
                        if let Some(ref tv) = sk.texture_value
                            && !tv.is_empty()
                        {
                            b.start_compound("Properties");
                            b.start_list("textures", 10, 1);
                            b.string("Value", tv);
                            b.end_compound(); // texture list item
                            b.end_compound(); // Properties
                        }
                        b.end_compound(); // SkullOwner
                    } else {
                        // MC 1.20.5+ (1.21.1 / 1.21.11 / 26.3) authentic `profile` compound
                        b.start_compound("profile");
                        if sk.uuid != [0, 0, 0, 0] {
                            b.int_array("id", &sk.uuid);
                        }
                        if let Some(ref pname) = sk.player_name
                            && !pname.is_empty()
                        {
                            b.string("name", pname);
                        }
                        if let Some(ref tv) = sk.texture_value
                            && !tv.is_empty()
                        {
                            b.start_list("properties", 10, 1);
                            b.string("name", "textures");
                            b.string("value", tv);
                            b.end_compound(); // property list item
                        }
                        b.end_compound(); // profile
                    }
                }
            }
            "create:copycat" | "copycats:copycat" | "copycats:multistate_copycat" => {
                if let Some(ref cc) = cd.copycat {
                    if !cc.material_data.is_empty() || be_id == "copycats:multistate_copycat" {
                        b.start_compound("material_data");
                        for (part_key, sub) in &cc.material_data {
                            b.start_compound(part_key);
                            write_nbt_blockstate_compound(b, "material", &sub.material);
                            let item_str = sub.consumed_item.as_deref().unwrap_or_else(|| {
                                sub.material.split('[').next().unwrap_or(&sub.material)
                            });
                            write_copycat_consumed_item(b, "consumedItem", item_str);
                            b.end_compound();
                        }
                        b.end_compound();
                    }
                    if let Some(ref mat) = cc.material {
                        write_nbt_blockstate_compound(b, "Material", mat);
                        let item_str = cc
                            .consumed_item
                            .as_deref()
                            .unwrap_or_else(|| mat.split('[').next().unwrap_or(mat));
                        write_copycat_consumed_item(b, "Item", item_str);
                        write_copycat_consumed_item(b, "consumedItem", item_str);
                    }
                }
            }
            _ => {
                if let Some(ref cc) = cd.copycat {
                    if let Some(ref mat) = cc.material {
                        write_nbt_blockstate_compound(b, "Material", mat);
                    }
                    if !cc.material_data.is_empty() {
                        b.start_compound("material_data");
                        for (part_key, sub) in &cc.material_data {
                            b.start_compound(part_key);
                            write_nbt_blockstate_compound(b, "material", &sub.material);
                            b.end_compound();
                        }
                        b.end_compound();
                    }
                }
                if let Some(ref raw_map) = cd.raw_nbt {
                    for (k, v) in raw_map {
                        // Never duplicate positional/envelope keys or already-emitted CustomName
                        if matches!(
                            k.as_str(),
                            "x" | "y" | "z" | "id" | "Id" | "Pos" | "keepPacked"
                        ) {
                            continue;
                        }
                        if k == "CustomName"
                            && cd.custom_name.as_deref().is_some_and(|s| !s.is_empty())
                        {
                            continue;
                        }
                        b.write_raw_nbt_entry(k, v);
                    }
                }
            }
        }
    } else if be_id == "minecraft:chiseled_bookshelf" {
        b.start_list("Items", 10, 0);
        b.int("last_interacted_slot", -1);
    }
}

/// Deterministic RFC-4122 v4-like 128-bit UUID ([i32; 4]) for MC 1.21.11 entities (zero external crate deps)
pub(super) fn deterministic_entity_uuid(id: &str, pos: [f64; 3]) -> [i32; 4] {
    let mut h1: u64 = 0xcbf29ce484222325;
    let mut h2: u64 = 0x9e3779b97f4a7c15;
    for b in id.as_bytes() {
        h1 ^= *b as u64;
        h1 = h1.wrapping_mul(0x100000001b3);
        h2 = h2.wrapping_add(*b as u64).wrapping_mul(0xbf58476d1ce4e5b9);
    }
    for &p in &pos {
        let bits = p.to_bits();
        h1 ^= bits;
        h1 = h1.wrapping_mul(0x100000001b3);
        h2 ^= bits.rotate_left(23);
        h2 = h2.wrapping_mul(0x94d049bb133111eb);
    }
    h1 ^= h1 >> 30;
    h1 = h1.wrapping_mul(0xbf58476d1ce4e5b9);
    h2 ^= h2 >> 27;
    h2 = h2.wrapping_mul(0x94d049bb133111eb);
    let w0 = (h1 >> 32) as u32;
    let w1 = ((h1 as u32) & 0xFFFF_0FFF) | 0x0000_4000;
    let w2 = (((h2 >> 32) as u32) & 0x3FFF_FFFF) | 0x8000_0000;
    let w3 = h2 as u32;
    [w0 as i32, w1 as i32, w2 as i32, w3 as i32]
}

pub(super) fn display_entity_mc_id(kind: &str) -> &'static str {
    match kind {
        "text_display" => "minecraft:text_display",
        "item_display" => "minecraft:item_display",
        _ => "minecraft:block_display",
    }
}

/// Write authentic MC 1.20.1 / 1.21.1 / 1.21.11 Display Entity NBT fields inside an open compound.
pub(super) fn write_display_entity_fields(
    b: &mut NbtBuf,
    de: &crate::world::DisplayEntity,
    pos: [f64; 3],
    include_id_and_pos: bool,
    ver: McVersion,
    palette: &crate::palette::Palette,
) {
    let eid = display_entity_mc_id(&de.kind);
    if include_id_and_pos {
        b.string("id", eid);
        b.start_list("Pos", 6, 3);
        b.write_f64_raw(pos[0]);
        b.write_f64_raw(pos[1]);
        b.write_f64_raw(pos[2]);
    }
    b.start_list("Motion", 6, 3);
    b.write_f64_raw(0.0);
    b.write_f64_raw(0.0);
    b.write_f64_raw(0.0);
    b.start_list("Rotation", 5, 2);
    b.write_f32_raw(0.0);
    b.write_f32_raw(0.0);

    let uuid = deterministic_entity_uuid(&de.id, de.pos);
    b.int_array("UUID", &uuid);
    b.byte("Invulnerable", 1);
    b.byte("NoGravity", 1);
    b.byte("OnGround", 0);

    let bb = match de.billboard.as_str() {
        "vertical" | "horizontal" | "center" => de.billboard.as_str(),
        _ => "fixed",
    };
    b.string("billboard", bb);
    b.float("view_range", de.view_range.clamp(0.1, 64.0));
    b.float("shadow_radius", 0.0);
    b.float("shadow_strength", 0.0);
    b.int("interpolation_duration", 0);
    b.int("teleport_duration", 0);

    if de.bright {
        b.start_compound("brightness");
        b.int("block", 15);
        b.int("sky", 15);
        b.end_compound();
    }
    if let Some(gc) = de.glow_color {
        b.int("glow_color_override", gc);
        b.byte("Glowing", 1);
    }
    if !de.tag.is_empty() {
        b.start_list("Tags", 8, 1);
        b.write_str_raw(&de.tag);
    }

    let q = crate::world::euler_to_quat_mc(de.yaw, de.pitch, de.roll);
    b.start_compound("transformation");
    b.start_list("left_rotation", 5, 4);
    b.write_f32_raw(q[0]);
    b.write_f32_raw(q[1]);
    b.write_f32_raw(q[2]);
    b.write_f32_raw(q[3]);
    b.start_list("right_rotation", 5, 4);
    b.write_f32_raw(0.0);
    b.write_f32_raw(0.0);
    b.write_f32_raw(0.0);
    b.write_f32_raw(1.0);
    b.start_list("scale", 5, 3);
    b.write_f32_raw(de.scale[0]);
    b.write_f32_raw(de.scale[1]);
    b.write_f32_raw(de.scale[2]);
    b.start_list("translation", 5, 3);
    b.write_f32_raw(de.translation[0]);
    b.write_f32_raw(de.translation[1]);
    b.write_f32_raw(de.translation[2]);
    b.end_compound();

    match de.kind.as_str() {
        "text_display" => {
            let col = if de.text_color.trim().is_empty() {
                "white"
            } else {
                de.text_color.trim()
            };
            if ver.uses_json_text_components() {
                // MC 1.20.1 & 1.21.1 require JSON-encoded text string
                let obj = if de.bold {
                    serde_json::json!({ "text": de.text, "color": col, "bold": true })
                } else {
                    serde_json::json!({ "text": de.text, "color": col })
                };
                b.string(
                    "text",
                    &serde_json::to_string(&obj).unwrap_or_else(|_| "\"\"".into()),
                );
            } else {
                // MC 1.21.5–1.21.11 native NBT Text Component Compound
                b.start_compound("text");
                b.string("text", &de.text);
                b.string("color", col);
                if de.bold {
                    b.byte("bold", 1);
                }
                b.end_compound();
            }
            b.int("line_width", 240);
            b.int("background", de.background);
            b.byte("text_opacity", -1);
            b.byte("shadow", 1);
            b.byte("see_through", 0);
            b.byte("default_background", 0);
            b.string("alignment", "center");
        }
        "item_display" => {
            let iid = if de.item_id.contains(':') {
                de.item_id.clone()
            } else if de.item_id.trim().is_empty() {
                "minecraft:nether_star".to_string()
            } else {
                format!("minecraft:{}", de.item_id.trim())
            };
            b.start_compound("item");
            b.string("id", &iid);
            if ver.uses_legacy_item_count() {
                b.byte("Count", 1);
            } else {
                b.int("count", 1);
            }
            b.end_compound();
            b.string("item_display", "fixed");
        }
        _ => {
            let raw_spec = if de.block_spec.trim().is_empty() {
                "minecraft:gold_block"
            } else {
                de.block_spec.trim()
            };
            let (adapted, _) = palette.normalize_spec_for(raw_spec, ver);
            b.start_compound("block_state");
            write_palette_entry_compound(b, &adapted);
        }
    }
}

pub(super) fn vanilla_entity_mc_id(kind: &str) -> &'static str {
    match kind {
        "glow_item_frame" => "minecraft:glow_item_frame",
        "painting" => "minecraft:painting",
        "armor_stand" => "minecraft:armor_stand",
        _ => "minecraft:item_frame",
    }
}

/// Write version-accurate MC 1.20.1 / 1.21.1 / 1.21.11 / 26.3 Vanilla decorative entity NBT fields
/// (`item_frame`, `glow_item_frame`, `painting`, `armor_stand`).
pub(super) fn write_vanilla_entity_fields(
    b: &mut NbtBuf,
    ve: &crate::world::VanillaEntity,
    pos_out: [f64; 3],
    bp_offset: [i32; 3],
    include_id_and_pos: bool,
    ver: McVersion,
) {
    let mc_id = vanilla_entity_mc_id(&ve.kind);
    if include_id_and_pos {
        b.string("id", mc_id);
        b.start_list("Pos", 6, 3);
        b.write_f64_raw(pos_out[0]);
        b.write_f64_raw(pos_out[1]);
        b.write_f64_raw(pos_out[2]);
    }
    b.start_list("Motion", 6, 3);
    b.write_f64_raw(0.0);
    b.write_f64_raw(0.0);
    b.write_f64_raw(0.0);
    b.start_list("Rotation", 5, 2);
    b.write_f32_raw(ve.rotation[0]);
    b.write_f32_raw(ve.rotation[1]);

    let uuid = deterministic_entity_uuid(&ve.id, ve.pos);
    b.int_array("UUID", &uuid);
    b.byte("Invulnerable", 1);
    if !ve.tag.is_empty() {
        b.start_list("Tags", 8, 1);
        b.write_str_raw(&ve.tag);
    }

    let write_item_stack = |buf: &mut NbtBuf, raw_id: &str, map_id: Option<i32>| {
        let iid = if raw_id.contains(':') {
            raw_id.to_string()
        } else {
            format!("minecraft:{}", raw_id.trim())
        };
        buf.string("id", &iid);
        if ver.uses_legacy_item_count() {
            buf.byte("Count", 1);
            if let Some(mid) = map_id {
                buf.start_compound("tag");
                buf.int("map", mid);
                buf.end_compound();
            }
        } else {
            buf.int("count", 1);
            if let Some(mid) = map_id {
                buf.start_compound("components");
                buf.int("minecraft:map_id", mid);
                buf.end_compound();
            }
        }
    };

    let write_block_pos = |buf: &mut NbtBuf| {
        let bp = ve
            .block_pos
            .map(|p| {
                [
                    p[0] - bp_offset[0],
                    p[1] - bp_offset[1],
                    p[2] - bp_offset[2],
                ]
            })
            .unwrap_or([
                pos_out[0].floor() as i32,
                pos_out[1].floor() as i32,
                pos_out[2].floor() as i32,
            ]);
        if ver.uses_json_text_components() {
            buf.int("TileX", bp[0]);
            buf.int("TileY", bp[1]);
            buf.int("TileZ", bp[2]);
        } else {
            buf.int_array("block_pos", &bp);
        }
    };

    match ve.kind.as_str() {
        "item_frame" | "glow_item_frame" => {
            write_block_pos(b);
            b.byte("Facing", ve.facing.min(5) as i8);
            b.byte("Invisible", if ve.invisible { 1 } else { 0 });
            b.byte("Fixed", if ve.fixed { 1 } else { 0 });
            b.byte("ItemRotation", (ve.item_rotation & 7) as i8);
            b.float("ItemDropChance", 1.0);
            if let Some(ref iid) = ve.item_id
                && !iid.trim().is_empty()
            {
                b.start_compound("Item");
                write_item_stack(b, iid, ve.map_id);
                b.end_compound();
            }
        }
        "painting" => {
            write_block_pos(b);
            b.byte("facing", (ve.facing & 3) as i8);
            let raw_var = ve.variant.as_deref().unwrap_or("minecraft:kebab").trim();
            let norm_var = if raw_var.is_empty() {
                "minecraft:kebab".to_string()
            } else if raw_var.contains(':') {
                raw_var.to_string()
            } else {
                format!("minecraft:{}", raw_var)
            };
            b.string("variant", &norm_var);
        }
        "armor_stand" => {
            b.byte("Invisible", if ve.invisible { 1 } else { 0 });
            b.byte("Small", if ve.small { 1 } else { 0 });
            b.byte("ShowArms", if ve.show_arms { 1 } else { 0 });
            b.byte("NoBasePlate", if ve.no_base_plate { 1 } else { 0 });
            b.byte("NoGravity", 1);
            if !ve.equipment.is_empty() {
                if ver.uses_json_text_components() {
                    b.start_list("ArmorItems", 10, 4);
                    for slot_k in ["feet", "legs", "chest", "head"] {
                        if let Some(iid) = ve.equipment.get(slot_k)
                            && !iid.trim().is_empty()
                        {
                            write_item_stack(b, iid, None);
                        }
                        b.end_compound();
                    }
                    b.start_list("HandItems", 10, 2);
                    for slot_k in ["mainhand", "offhand"] {
                        if let Some(iid) = ve.equipment.get(slot_k)
                            && !iid.trim().is_empty()
                        {
                            write_item_stack(b, iid, None);
                        }
                        b.end_compound();
                    }
                } else {
                    b.start_compound("equipment");
                    for (slot_k, iid) in &ve.equipment {
                        if !iid.trim().is_empty() {
                            b.start_compound(slot_k);
                            write_item_stack(b, iid, None);
                            b.end_compound();
                        }
                    }
                    b.end_compound();
                }
            }
        }
        _ => {}
    }
}

pub(super) fn encode_entity_chunk_nbt(
    cx: i32,
    cz: i32,
    display_entities: &[&crate::world::DisplayEntity],
    vanilla_entities: &[&crate::world::VanillaEntity],
    ver: McVersion,
    palette: &crate::palette::Palette,
) -> Vec<u8> {
    let mut b = NbtBuf::new();
    b.start_compound("");
    b.int("DataVersion", ver.data_version());
    b.int_array("Position", &[cx, cz]);
    b.start_list(
        "Entities",
        10,
        (display_entities.len() + vanilla_entities.len()) as i32,
    );
    for de in display_entities {
        write_display_entity_fields(&mut b, de, de.pos, true, ver, palette);
        b.end_compound();
    }
    for ve in vanilla_entities {
        write_vanilla_entity_fields(&mut b, ve, ve.pos, [0, 0, 0], true, ver);
        b.end_compound();
    }
    b.end_compound();
    b.0
}
