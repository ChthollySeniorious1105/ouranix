use crate::mcp::text_ok;
use crate::projects::now_unix;
use crate::server::{AppState, WsEvent};
use serde_json::{Value, json};
use std::sync::Arc;

pub(super) fn dispatch(
    state: Arc<AppState>,
    tool: &str,
    args: &Value,
    arg_world: Option<&str>,
) -> Result<Value, String> {
    match tool {
        "ouranix_spawn_display_entities" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let raw_list: Vec<&Value> =
                if let Some(arr) = args.get("entries").and_then(|v| v.as_array()) {
                    arr.iter().take(500).collect()
                } else {
                    vec![args]
                };
            if raw_list.is_empty() {
                return Err("entries must contain at least one Display Entity spec".into());
            }
            let (spawned, all_displays, info) = {
                let mut w = wf.world.write();
                let mut added: Vec<crate::world::DisplayEntity> =
                    Vec::with_capacity(raw_list.len());
                let base_ts = now_unix() % 100000;
                for (i, item) in raw_list.iter().enumerate() {
                    let kind_raw = item
                        .get("kind")
                        .and_then(|v| v.as_str())
                        .unwrap_or("block_display")
                        .trim()
                        .to_lowercase();
                    let kind = match kind_raw.as_str() {
                        "text_display" | "text" => "text_display".to_string(),
                        "item_display" | "item" => "item_display".to_string(),
                        _ => "block_display".to_string(),
                    };
                    let pos = if let Some(pa) = item.get("pos").and_then(|v| v.as_array()) {
                        if pa.len() >= 3 {
                            [
                                pa[0].as_f64().unwrap_or(0.0),
                                pa[1].as_f64().unwrap_or(65.0),
                                pa[2].as_f64().unwrap_or(0.0),
                            ]
                        } else {
                            return Err(format!("Entry #{}: pos must be [x, y, z]", i));
                        }
                    } else if item.get("x").is_some() && item.get("z").is_some() {
                        [
                            item["x"].as_f64().unwrap_or(0.0),
                            item.get("y").and_then(|v| v.as_f64()).unwrap_or(65.0),
                            item["z"].as_f64().unwrap_or(0.0),
                        ]
                    } else {
                        return Err(format!("Entry #{}: missing required `pos: [x,y,z]`", i));
                    };
                    let parse_vec3 = |k: &str, def: [f32; 3]| -> [f32; 3] {
                        item.get(k)
                            .and_then(|v| v.as_array())
                            .filter(|a| a.len() >= 3)
                            .map(|a| {
                                [
                                    a[0].as_f64().unwrap_or(def[0] as f64) as f32,
                                    a[1].as_f64().unwrap_or(def[1] as f64) as f32,
                                    a[2].as_f64().unwrap_or(def[2] as f64) as f32,
                                ]
                            })
                            .unwrap_or(def)
                    };
                    let scale = parse_vec3("scale", [1.0, 1.0, 1.0]);
                    let scale = [
                        scale[0].clamp(0.02, 64.0),
                        scale[1].clamp(0.02, 64.0),
                        scale[2].clamp(0.02, 64.0),
                    ];
                    let translation = parse_vec3("translation", [0.0, 0.0, 0.0]);
                    let yaw = item.get("yaw").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
                    let pitch = item.get("pitch").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
                    let roll = item.get("roll").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;

                    let block_spec = if kind == "block_display" {
                        let raw_b = item
                            .get("block")
                            .or_else(|| item.get("block_spec"))
                            .and_then(|v| v.as_str())
                            .unwrap_or("minecraft:gold_block");
                        let (norm, _) = w.palette.normalize_spec(raw_b);
                        // Ensure block is registered in world palette so raycast & Ouranix Studio can look up its exact tile!
                        let _ = w.palette.get_or_insert(&norm);
                        norm
                    } else {
                        String::new()
                    };
                    let item_id = if kind == "item_display" {
                        let raw_i = item
                            .get("item")
                            .or_else(|| item.get("item_id"))
                            .and_then(|v| v.as_str())
                            .unwrap_or("minecraft:nether_star")
                            .trim();
                        if raw_i.contains(':') {
                            raw_i.to_string()
                        } else {
                            format!("minecraft:{}", raw_i)
                        }
                    } else {
                        String::new()
                    };
                    let text = item
                        .get("text")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let text_color = item
                        .get("text_color")
                        .and_then(|v| v.as_str())
                        .unwrap_or("white")
                        .to_string();
                    let bold = item.get("bold").and_then(|v| v.as_bool()).unwrap_or(false);
                    let background = item
                        .get("background")
                        .and_then(|v| v.as_i64())
                        .unwrap_or(0x40000000) as i32;
                    let billboard = match item
                        .get("billboard")
                        .and_then(|v| v.as_str())
                        .unwrap_or(if kind == "text_display" {
                            "center"
                        } else {
                            "fixed"
                        })
                        .to_lowercase()
                        .as_str()
                    {
                        "vertical" => "vertical",
                        "horizontal" => "horizontal",
                        "center" => "center",
                        _ => "fixed",
                    }
                    .to_string();
                    let bright = item.get("bright").and_then(|v| v.as_bool()).unwrap_or(true);
                    let view_range = item
                        .get("view_range")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(2.5)
                        .clamp(0.1, 64.0) as f32;
                    let glow_color = item
                        .get("glow_color")
                        .and_then(|v| v.as_i64())
                        .map(|n| n as i32);
                    let tag = item
                        .get("tag")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .trim()
                        .to_string();
                    let id = item
                        .get("id")
                        .and_then(|v| v.as_str())
                        .filter(|s| !s.trim().is_empty())
                        .map(|s| s.trim().to_string())
                        .unwrap_or_else(|| {
                            format!("de-{}-{}", base_ts, w.display_entities.len() + 1)
                        });

                    let de = crate::world::DisplayEntity {
                        id,
                        kind,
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
                    };
                    if added.is_empty() {
                        w.begin_tx("spawn_display_entities", false);
                    }
                    w.push_display_entity(de.clone());
                    added.push(de);
                }
                if !added.is_empty() {
                    w.commit_tx();
                }
                (added, w.display_entities.clone(), w.info())
            };
            let _ = wf.tx_ws.send(WsEvent::Text(
                json!({
                    "type": "display_entities_updated",
                    "world_id": wf.id,
                    "display_entities": all_displays,
                    "info": info,
                    "activity": format!("放置 {} 个展示实体 (Display Entities)", spawned.len())
                })
                .to_string(),
            ));
            Ok(text_ok(json!({
                "ok": true,
                "world_id": wf.id,
                "spawned_count": spawned.len(),
                "total_display_entities": all_displays.len(),
                "spawned_ids": spawned.iter().map(|d| d.id.clone()).collect::<Vec<_>>(),
            })))
        }
        "ouranix_list_display_entities" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let tag_f = args
                .get("tag")
                .and_then(|v| v.as_str())
                .map(|s| s.trim())
                .filter(|s| !s.is_empty());
            let w = wf.world.read();
            let list: Vec<&crate::world::DisplayEntity> = w
                .display_entities
                .iter()
                .filter(|d| tag_f.is_none_or(|t| d.tag == t))
                .collect();
            Ok(text_ok(json!({
                "ok": true,
                "world_id": wf.id,
                "count": list.len(),
                "total": w.display_entities.len(),
                "display_entities": list,
            })))
        }
        "ouranix_clear_display_entities" => {
            let wf = state.workflows.get_or_create(arg_world, None);
            let id_f = args
                .get("id")
                .and_then(|v| v.as_str())
                .map(|s| s.trim())
                .filter(|s| !s.is_empty());
            let tag_f = args
                .get("tag")
                .and_then(|v| v.as_str())
                .map(|s| s.trim())
                .filter(|s| !s.is_empty());
            let all_flag = args.get("all").and_then(|v| v.as_bool()).unwrap_or(false);
            let bounds_f = args.get("bounds").and_then(|v| v.as_array()).and_then(|a| {
                if a.len() == 6 {
                    let x0 = a[0].as_f64().unwrap_or(0.0);
                    let y0 = a[1].as_f64().unwrap_or(0.0);
                    let z0 = a[2].as_f64().unwrap_or(0.0);
                    let x1 = a[3].as_f64().unwrap_or(0.0);
                    let y1 = a[4].as_f64().unwrap_or(0.0);
                    let z1 = a[5].as_f64().unwrap_or(0.0);
                    Some([
                        x0.min(x1),
                        y0.min(y1),
                        z0.min(z1),
                        x0.max(x1),
                        y0.max(y1),
                        z0.max(z1),
                    ])
                } else {
                    None
                }
            });
            let (removed, remaining, info) = {
                let mut w = wf.world.write();
                w.begin_tx("clear_display_entities", false);
                let rem = if all_flag {
                    w.clear_display_entities()
                } else {
                    w.retain_display_entities(|d| {
                        if let Some(tid) = id_f
                            && d.id == tid
                        {
                            return false;
                        }
                        if let Some(tg) = tag_f
                            && d.tag == tg
                        {
                            return false;
                        }
                        if let Some(b) = bounds_f
                            && d.pos[0] >= b[0]
                            && d.pos[0] <= b[3]
                            && d.pos[1] >= b[1]
                            && d.pos[1] <= b[4]
                            && d.pos[2] >= b[2]
                            && d.pos[2] <= b[5]
                        {
                            return false;
                        }
                        true
                    })
                };
                w.commit_tx();
                (rem, w.display_entities.clone(), w.info())
            };
            let _ = wf.tx_ws.send(WsEvent::Text(
                json!({
                    "type": "display_entities_updated",
                    "world_id": wf.id,
                    "display_entities": remaining,
                    "info": info,
                    "activity": format!("清除 {} 个展示实体", removed)
                })
                .to_string(),
            ));
            Ok(text_ok(json!({
                "ok": true,
                "world_id": wf.id,
                "removed": removed,
                "remaining": remaining.len(),
            })))
        }
        _ => unreachable!(),
    }
}
