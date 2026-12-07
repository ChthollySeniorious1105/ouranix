mod display_entities;
mod mods_and_packs;
mod world_io;

use crate::server::AppState;
use serde_json::Value;
use std::sync::Arc;

pub(in crate::mcp) fn handles(tool: &str) -> bool {
    matches!(
        tool,
        "ouranix_apply_voxel_bin"
            | "ouranix_import_world"
            | "ouranix_focus_viewport"
            | "ouranix_survey_map"
            | "ouranix_set_mc_version"
            | "ouranix_build_mapart"
            | "ouranix_export_schem"
            | "ouranix_export_litematic"
            | "ouranix_export_schematic"
            | "ouranix_export_world"
            | "ouranix_import_mod"
            | "ouranix_list_mods"
            | "ouranix_list_mod_blocks"
            | "ouranix_spawn_display_entities"
            | "ouranix_list_display_entities"
            | "ouranix_clear_display_entities"
    )
}

pub(in crate::mcp) async fn dispatch(
    state: Arc<AppState>,
    tool: &str,
    args: &Value,
    arg_world: Option<&str>,
    agent_id: Option<&str>,
) -> Result<Value, String> {
    let _ = agent_id;
    match tool {
        "ouranix_apply_voxel_bin"
        | "ouranix_import_world"
        | "ouranix_focus_viewport"
        | "ouranix_survey_map"
        | "ouranix_set_mc_version"
        | "ouranix_build_mapart"
        | "ouranix_export_schem"
        | "ouranix_export_litematic"
        | "ouranix_export_schematic"
        | "ouranix_export_world" => world_io::dispatch(state, tool, args, arg_world).await,
        "ouranix_import_mod" | "ouranix_list_mods" | "ouranix_list_mod_blocks" => {
            mods_and_packs::dispatch(state, tool, args, arg_world).await
        }
        "ouranix_spawn_display_entities"
        | "ouranix_list_display_entities"
        | "ouranix_clear_display_entities" => {
            display_entities::dispatch(state, tool, args, arg_world)
        }
        _ => Err(crate::mcp::protocol::suggest_similar_tools(tool)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::make_test_app_state;
    use serde_json::json;

    #[tokio::test]
    async fn test_dispatch_io_version_display_entities_and_mod_path_confinement() {
        let (st, tmp) = make_test_app_state("mcp_dispatch_io");

        // 1. Set MC version to 1.20.1
        let r_ver = dispatch(
            st.clone(),
            "ouranix_set_mc_version",
            &json!({"mc_version": "1.20.1"}),
            Some("ut_io"),
            None,
        )
        .await
        .expect("set_mc_version should succeed");
        assert!(
            r_ver["content"][0]["text"]
                .as_str()
                .unwrap_or("")
                .contains("1.20.1")
        );

        // 2. Mod local_path outside mods/ sandbox MUST be rejected
        let r_bad_mod = dispatch(
            st.clone(),
            "ouranix_import_mod",
            &json!({"local_path": "../../../etc/passwd"}),
            Some("ut_io"),
            None,
        )
        .await;
        assert!(
            r_bad_mod.is_err(),
            "Out-of-sandbox mod local_path must fail"
        );

        // 3. Display entities spawn -> list -> clear roundtrip
        let r_spawn = dispatch(
            st.clone(),
            "ouranix_spawn_display_entities",
            &json!({"kind": "block_display", "block": "lantern", "pos": [1.0, 65.0, 1.0], "tag": "ut_lamp"}),
            Some("ut_io"),
            None,
        )
        .await
        .expect("spawn_display_entities should succeed");
        assert!(
            r_spawn["content"][0]["text"]
                .as_str()
                .unwrap_or("")
                .contains("\"ok\": true")
        );

        let r_list = dispatch(
            st.clone(),
            "ouranix_list_display_entities",
            &json!({"tag": "ut_lamp"}),
            Some("ut_io"),
            None,
        )
        .await
        .expect("list_display_entities should succeed");
        assert!(
            r_list["content"][0]["text"]
                .as_str()
                .unwrap_or("")
                .contains("ut_lamp")
        );

        let r_clear = dispatch(
            st.clone(),
            "ouranix_clear_display_entities",
            &json!({"all": true}),
            Some("ut_io"),
            None,
        )
        .await
        .expect("clear_display_entities should succeed");
        assert!(
            r_clear["content"][0]["text"]
                .as_str()
                .unwrap_or("")
                .contains("\"remaining\": 0")
        );

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[tokio::test]
    async fn test_remote_mode_confines_voxel_import_mapart_and_inplace_patch() {
        let (st, tmp) = crate::server::make_test_app_state_with_remote("mcp_io_remote", true);
        let outside_dir =
            std::env::temp_dir().join(format!("ouranix_outside_{}", crate::projects::now_unix()));
        let _ = std::fs::create_dir_all(&outside_dir);
        let outside_file = outside_dir.join("secret.bin");
        std::fs::write(&outside_file, b"OVOX").unwrap();
        let outside_file_s = outside_file.to_string_lossy().to_string();
        let outside_dir_s = outside_dir.to_string_lossy().to_string();

        for (tool, args) in [
            ("ouranix_apply_voxel_bin", json!({"path": outside_file_s})),
            ("ouranix_import_world", json!({"path": outside_file_s})),
            ("ouranix_build_mapart", json!({"path": outside_file_s})),
            (
                "ouranix_export_world",
                json!({"patch_world_dir": outside_dir_s}),
            ),
        ] {
            let err = dispatch(st.clone(), tool, &args, Some("ut_rem"), None)
                .await
                .expect_err(&format!("Remote mode must block {} on outside path", tool));
            assert!(
                err.contains("Remote mode"),
                "Expected Remote mode confinement error for {}: {}",
                tool,
                err
            );
        }

        let _ = std::fs::remove_dir_all(&outside_dir);
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
