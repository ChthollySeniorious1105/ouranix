mod details_ops;
mod library_ops;
mod study;

use crate::server::AppState;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

pub(super) fn parse_remap(a: &Value) -> HashMap<String, String> {
    let mut m = HashMap::new();
    if let Some(obj) = a.get("palette_remap").and_then(|v| v.as_object()) {
        for (k, v) in obj {
            if let Some(vs) = v.as_str() {
                m.insert(k.clone(), vs.to_string());
            }
        }
    }
    m
}

pub(super) fn parse_paste_opts(a: &Value) -> crate::library::PasteAssetOptions {
    crate::library::PasteAssetOptions {
        rotate_y: a.get("rotate_y").and_then(|v| v.as_i64()).unwrap_or(0) as i32,
        mirror_x: a.get("mirror_x").and_then(|v| v.as_bool()).unwrap_or(false),
        mirror_z: a.get("mirror_z").and_then(|v| v.as_bool()).unwrap_or(false),
        use_anchor: a
            .get("use_anchor")
            .and_then(|v| v.as_bool())
            .unwrap_or(true),
        auto_ground: a
            .get("auto_ground")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        skip_air: a.get("skip_air").and_then(|v| v.as_bool()).unwrap_or(true),
        palette_remap: parse_remap(a),
        foundation_block: a
            .get("foundation_block")
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty()),
        foundation_max_drop: a
            .get("foundation_max_drop")
            .and_then(|v| v.as_i64())
            .unwrap_or(16) as i32,
    }
}

pub(super) fn loaded_mod_ns(state: &AppState) -> HashSet<String> {
    let m = state.mods.read();
    m.mods
        .iter()
        .flat_map(|md| md.namespaces.iter().cloned())
        .collect()
}

pub(super) fn parse_tags(a: &Value) -> Vec<String> {
    if let Some(arr) = a.get("tags").and_then(|v| v.as_array()) {
        arr.iter()
            .filter_map(|v| v.as_str().map(|s| s.to_string()))
            .collect()
    } else if let Some(s) = a.get("tags").and_then(|v| v.as_str()) {
        s.split(',')
            .map(|x| x.trim().to_string())
            .filter(|x| !x.is_empty())
            .collect()
    } else {
        Vec::new()
    }
}

pub(super) fn parse_sockets(a: &Value) -> Vec<crate::library::AssetSocket> {
    a.get("sockets")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|it| {
                    let pos_a = it.get("pos")?.as_array()?;
                    if pos_a.len() < 3 {
                        return None;
                    }
                    Some(crate::library::AssetSocket {
                        name: it
                            .get("name")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string(),
                        pos: [
                            pos_a[0].as_i64().unwrap_or(0) as i32,
                            pos_a[1].as_i64().unwrap_or(0) as i32,
                            pos_a[2].as_i64().unwrap_or(0) as i32,
                        ],
                        dir: it
                            .get("dir")
                            .and_then(|v| v.as_str())
                            .unwrap_or("north")
                            .to_string(),
                        kind: it
                            .get("kind")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string(),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

pub(in crate::mcp) async fn handle_template(
    state: Arc<AppState>,
    args: &Value,
    arg_world: Option<&str>,
    agent_id: Option<&str>,
) -> Result<Value, String> {
    let _ = agent_id;
    let wf = state.workflows.get_or_create(arg_world, None);
    let act = args
        .get("action")
        .and_then(|v| v.as_str())
        .unwrap_or("list")
        .trim()
        .to_lowercase();

    match act.as_str() {
        "seed_starter_library"
        | "install_starter_pack"
        | "study_library_cluster"
        | "perturb_prompt"
        | "study_cluster"
        | "induce_invariants" => study::handle(&state, &wf, &act, args),
        "save" | "import_file" | "import_pack" | "search" | "inspect" | "preview" | "snap"
        | "scatter" | "export_pack" | "delete_asset" => {
            library_ops::handle(&state, &wf, &act, args).await
        }
        _ => details_ops::handle(&state, &wf, &act, args),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::make_test_app_state;
    use serde_json::json;

    #[tokio::test]
    async fn test_tool_template_list_perturb_and_search_details() {
        let (st, tmp) = make_test_app_state("mcp_tool_template");

        let r_list = handle_template(st.clone(), &json!({"action": "list"}), Some("ut_tpl"), None)
            .await
            .expect("list action should succeed");
        let list_txt = r_list["content"][0]["text"].as_str().unwrap_or("");
        assert!(
            list_txt.contains("library_count"),
            "list must return library_count: {}",
            list_txt
        );

        let r_pert = handle_template(
            st.clone(),
            &json!({"action": "perturb_prompt", "prompt": "江南水乡茶馆", "seed": 42}),
            Some("ut_tpl"),
            None,
        )
        .await
        .expect("perturb_prompt should succeed");
        let pert_txt = r_pert["content"][0]["text"].as_str().unwrap_or("");
        assert!(
            pert_txt.contains("slot_template"),
            "perturb_prompt must return slot_template: {}",
            pert_txt
        );

        let r_det = handle_template(
            st.clone(),
            &json!({"action": "search_details", "query": "lantern", "limit": 5}),
            Some("ut_tpl"),
            None,
        )
        .await
        .expect("search_details should succeed");
        let det_txt = r_det["content"][0]["text"].as_str().unwrap_or("");
        assert!(
            det_txt.contains("results") || det_txt.contains("details"),
            "search_details output: {}",
            det_txt
        );

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[tokio::test]
    async fn test_remote_mode_confines_library_import_file() {
        let (st, tmp) = crate::server::make_test_app_state_with_remote("mcp_tpl_remote", true);
        let outside_file = std::env::temp_dir().join(format!(
            "ouranix_tpl_out_{}.litematic",
            crate::projects::now_unix()
        ));
        std::fs::write(&outside_file, b"not_a_litematic").unwrap();

        let err = handle_template(
            st.clone(),
            &json!({"action": "import_file", "path": outside_file.to_string_lossy().to_string()}),
            Some("ut_tpl_rem"),
            None,
        )
        .await
        .expect_err("Remote mode must block library import_file outside workspace");
        assert!(err.contains("Remote mode"), "Unexpected error: {}", err);

        let _ = std::fs::remove_file(&outside_file);
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
