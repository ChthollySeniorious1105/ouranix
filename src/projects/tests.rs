use super::*;
use crate::mc_version::McVersion;
use std::path::Path;

#[test]
fn test_our3_decode_reads_mc_version_before_palette() {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let mut src = World::new(&assets);
    src.set_mc_version(McVersion::V1_20_1, false);
    src.mod_loader = "forge".to_string();

    let grass_id = src.palette.get_or_insert("short_grass");
    let chain_id = src.palette.get_or_insert("iron_chain[axis=y]");
    assert_eq!(src.palette.vis(grass_id).full_spec, "minecraft:grass");
    assert_eq!(
        src.palette.vis(chain_id).full_spec,
        "minecraft:chain[axis=y]"
    );
    src.set_id(0, 64, 0, grass_id);
    src.set_id(1, 64, 0, chain_id);

    let bytes = encode_world_ovz(&src).expect("encode OUR3");

    // Decode into a brand-new default (1.21.11) world
    let mut dst = World::new(&assets);
    assert_eq!(dst.mc_version, McVersion::V1_21_11);
    let count = decode_world_ovz(&mut dst, &bytes).expect("decode OUR3");
    assert_eq!(count, 2);
    assert_eq!(dst.mc_version, McVersion::V1_20_1);
    assert_eq!(dst.palette.target_version, McVersion::V1_20_1);
    assert_eq!(dst.mod_loader, "forge");

    let g_spec = &dst.palette.vis(dst.get_id(0, 64, 0)).full_spec;
    let c_spec = &dst.palette.vis(dst.get_id(1, 64, 0)).full_spec;
    assert_eq!(
        g_spec, "minecraft:grass",
        "1.20.1 grass must NOT turn into grass_block or short_grass on reload"
    );
    assert_eq!(
        c_spec, "minecraft:chain[axis=y]",
        "1.20.1 chain must NOT turn into iron_chain on reload"
    );
}

#[test]
fn test_atomic_save_bak_recovery_and_idle_autosave() {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let tmp_proj = std::env::temp_dir().join("ouranix_test_v010_projects");
    let tmp_mods = std::env::temp_dir().join("ouranix_test_v010_mods");
    let _ = fs::remove_dir_all(&tmp_proj);
    let _ = fs::remove_dir_all(&tmp_mods);
    fs::create_dir_all(&tmp_proj).unwrap();
    fs::create_dir_all(&tmp_mods).unwrap();

    let mods = Arc::new(crate::lock_order::ModsRwLock::new(
        crate::mods::ModRegistry::init(assets.clone(), tmp_mods.clone()),
    ));
    let mgr = WorkflowManager::init(assets.clone(), tmp_proj.clone(), mods.clone());
    let wf = mgr.get_or_create(Some("alpha"), Some("Alpha"));
    {
        let mut w = wf.world.write();
        let b = w.palette.get_or_insert("gold_block");
        w.set_id(1, 64, 1, b);
    }
    // Save #1 -> creates alpha.ouranix
    mgr.save_workflow(Some("alpha")).unwrap();
    assert!(tmp_proj.join("alpha.ouranix").is_file());

    // Modify + Save #2 -> creates alpha.ouranix.bak containing Save #1!
    {
        let mut w = wf.world.write();
        let b2 = w.palette.get_or_insert("emerald_block");
        w.set_id(2, 64, 2, b2);
    }
    mgr.save_workflow(Some("alpha")).unwrap();
    assert!(tmp_proj.join("alpha.ouranix.bak").is_file());

    // Simulate corrupt primary file -> load_workflow MUST recover cleanly from .bak!
    fs::write(tmp_proj.join("alpha.ouranix"), b"CORRUPTED_BYTES").unwrap();
    let (wf_rec, _) = mgr.load_workflow("alpha").unwrap();
    {
        let w = wf_rec.world.read();
        assert_eq!(w.palette.vis(w.get_id(1, 64, 1)).base_name, "gold_block");
    }

    // Modify again and trigger idle autosave pass with idle_secs = 0
    {
        let mut w = wf_rec.world.write();
        let b3 = w.palette.get_or_insert("diamond_block");
        w.set_id(3, 64, 3, b3);
    }
    let auto_n = mgr.run_idle_autosave_pass(0);
    assert_eq!(auto_n, 1);
    assert!(tmp_proj.join("alpha.autosave.ouranix").is_file());

    // Fresh WorkflowManager restart MUST recover the autosave snapshot cleanly!
    let mgr2 = WorkflowManager::init(assets, tmp_proj.clone(), mods);
    let wf2 = mgr2.get_or_create(Some("alpha"), None);
    {
        let w = wf2.world.read();
        assert_eq!(w.palette.vis(w.get_id(3, 64, 3)).base_name, "diamond_block");
    }

    let _ = fs::remove_dir_all(&tmp_proj);
    let _ = fs::remove_dir_all(&tmp_mods);
}

#[test]
fn test_our3_embedded_custom_heads_survive_empty_library_and_mesh_for_webgl() {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let tmp_root_a = std::env::temp_dir().join("ouranix_test_heads_a");
    let tmp_root_b = std::env::temp_dir().join("ouranix_test_heads_b");
    let _ = fs::remove_dir_all(&tmp_root_a);
    let _ = fs::remove_dir_all(&tmp_root_b);
    let proj_a = tmp_root_a.join("projects");
    let mods_a = tmp_root_a.join("mods");
    let mods_b = tmp_root_b.join("mods");
    fs::create_dir_all(&proj_a).unwrap();
    fs::create_dir_all(&mods_a).unwrap();
    fs::create_dir_all(&mods_b).unwrap();

    // 1. Machine A: paint a 2-layer 3D custom head, place it, and save `.ouranix`
    let reg_a = Arc::new(crate::lock_order::ModsRwLock::new(
        crate::mods::ModRegistry::init(assets.clone(), mods_a),
    ));
    let head_def = crate::custom_heads::parse_custom_head_from_args(&serde_json::json!({
        "head_id": "test_jade_lantern",
        "custom_name": "测试翡翠宫灯",
        "material": "emissive",
        "emissive": true,
        "palette": { "G": "#f0c243", "J": "#2d9c82", "W": "#fff7d6", ".": "transparent" },
        "faces": { "all": ["GGGGGGGG", "GJJJJJJG", "GJWWWWJG", "GJWWWWJG", "GJWWWWJG", "GJWWWWJG", "GJJJJJJG", "GGGGGGGG"] },
        "hat_faces": { "front": ["GGGGGGGG", "G......G", "........", "........", "........", "........", "G......G", "GGGGGGGG"] }
    }))
    .expect("parse custom head");
    {
        let mut m = reg_a.write();
        m.register_custom_head(head_def, true)
            .expect("register head");
    }
    let mgr_a = WorkflowManager::init(assets.clone(), proj_a.clone(), reg_a.clone());
    let wf_a = mgr_a.get_or_create(Some("head_room"), Some("Head Room"));
    {
        let m = reg_a.read();
        let mut w = wf_a.world.write();
        w.palette.sync_from_mods(&m);
        let bid = w
            .palette
            .get_or_insert("minecraft:player_head[rotation=2,ouranix_head=test_jade_lantern]");
        w.set_id(2, 65, 2, bid);
    }
    mgr_a
        .save_workflow(Some("head_room"))
        .expect("save head_room");

    // 2. Machine B: brand-new empty `library/custom_heads/` (0 persisted heads on disk!), open same `.ouranix`!
    let reg_b = Arc::new(crate::lock_order::ModsRwLock::new(
        crate::mods::ModRegistry::init(assets.clone(), mods_b),
    ));
    assert_eq!(reg_b.read().custom_heads.len(), 0);
    let mgr_b = WorkflowManager::init(assets, proj_a.clone(), reg_b.clone());
    let wf_b = mgr_b.get_or_create(Some("head_room"), None);

    // Embedded custom head MUST auto-rehydrate into ModRegistry & World palette & OCH2 WebGL2 chunk mesh!
    let (head_tiles, atlas_ver) = {
        let m = reg_b.read();
        let rh = m
            .custom_heads
            .get("test_jade_lantern")
            .expect("embedded custom head must auto-rehydrate on load even with empty library/");
        assert!(rh.hat_tiles.is_some(), "3D hat layer must be preserved");
        (rh.face_tiles, m.atlas_version)
    };
    assert!(
        atlas_ver >= 2,
        "atlas_version must bump when embedded heads load"
    );

    let w_b = wf_b.world.read();
    let vis = w_b.palette.vis(w_b.get_id(2, 65, 2));
    assert_eq!(vis.side_tile, head_tiles[crate::custom_heads::HEAD_FRONT]);
    assert!(vis.emissive);
    let bm = vis
        .baked_model
        .as_ref()
        .expect("head must have 3D baked_model");
    assert!(
        bm.boxes.len() > 1,
        "head must include core cube + 3D extruded hat relief boxes"
    );

    // Verify binary OCH2 WebGL2 mesh contains the custom head's dynamic tile index & hi-res UV flag (bit0|bit4 = 17)
    let bin = crate::mesher::mesh_chunk_binary(&w_b, 0, 0);
    assert_eq!(&bin[0..4], b"OCH2");
    let op_verts = u32::from_le_bytes([bin[16], bin[17], bin[18], bin[19]]) as usize;
    assert!(op_verts >= 24);
    let mut saw_custom_tile = false;
    for vi in 0..op_verts {
        let base = 24 + vi * 16;
        let tile = u16::from_le_bytes([bin[base + 10], bin[base + 11]]);
        let flag = u16::from_le_bytes([bin[base + 14], bin[base + 15]]);
        if tile == head_tiles[crate::custom_heads::HEAD_FRONT] && (flag & 17) == 17 {
            saw_custom_tile = true;
            break;
        }
    }
    assert!(
        saw_custom_tile,
        "OCH2 mesh must emit custom head dynamic tile + hi-res UV flag for WebGL2!"
    );

    let _ = fs::remove_dir_all(&tmp_root_a);
    let _ = fs::remove_dir_all(&tmp_root_b);
}

#[test]
fn test_lru_world_eviction_transparent_reload_and_scoped_undo() {
    let tmp = std::env::temp_dir().join(format!("ouranix_lru_test_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let mods = Arc::new(crate::lock_order::ModsRwLock::new(
        crate::mods::ModRegistry::init(assets.clone(), tmp.join("mods")),
    ));
    let mgr = WorkflowManager::init(assets, tmp.join("projects"), mods);
    // Cap resident worlds at 2 and undo stack at 4
    mgr.set_memory_limits(2, 4);

    let wf_a = mgr.get_or_create(Some("world_a"), Some("World A"));
    {
        let mut w = wf_a.world.write();
        let stone = w.palette.get_or_insert("stone_bricks");
        let gold = w.palette.get_or_insert("gold_block");
        w.begin_tx("tower_base", false);
        for x in 0..=3 {
            w.set_id(x, 64, 0, stone);
        }
        w.commit_tx();
        let diff1 = w
            .last_diff_summary()
            .cloned()
            .expect("diff_summary recorded");
        assert_eq!(diff1.changed_voxels, 4);
        assert_eq!(diff1.bbox, Some([0, 64, 0, 3, 64, 0]));
        assert_eq!(diff1.material_deltas[0], ("stone_bricks".to_string(), 4));

        w.begin_tx("gold_trim", false);
        for x in 10..=12 {
            w.set_id(x, 64, 0, gold);
        }
        w.commit_tx();

        // Scoped bbox undo on ONLY [10..12] leaves tower_base [0..3] intact!
        let (lbl, rev, _) = w
            .undo_in_bbox([10, 64, 0, 12, 64, 0], None, 1)
            .expect("bbox undo");
        assert_eq!(lbl, "gold_trim");
        assert_eq!(rev, 3);
        assert_eq!(w.get_id(11, 64, 0), 0);
        assert_eq!(w.get_id(1, 64, 0), stone);

        // Scoped label undo on buried "tower_base" reverts [0..3]!
        let (lbl2, rev2, _) = w.undo_by_label("tower_base").expect("label undo");
        assert_eq!(lbl2, "tower_base");
        assert_eq!(rev2, 4);
        assert_eq!(w.get_id(1, 64, 0), 0);

        // Place marker block to verify LRU disk offload + lazy reload preserves world contents!
        w.begin_tx("marker", false);
        w.set_id(5, 70, 5, gold);
        w.commit_tx();
    }
    // Switch active to world_b, then create world_c -> forces LRU eviction of world_a (resident cap = 2)!
    let wf_b = mgr.get_or_create(Some("world_b"), Some("World B"));
    let _ = mgr.set_active("world_b");
    {
        let mut w = wf_b.world.write();
        let b = w.palette.get_or_insert("oak_planks");
        w.set_id(0, 64, 0, b);
    }
    let _wf_c = mgr.get_or_create(Some("world_c"), Some("World C"));
    assert!(
        mgr.resident_world_count() <= 2,
        "Resident world count must stay <= 2, got {}",
        mgr.resident_world_count()
    );
    assert!(
        !*wf_a.loaded.read(),
        "Idle LRU world_a should have been evicted from RAM!"
    );
    assert!(
        wf_a.world.read().chunks.is_empty(),
        "Evicted world_a chunks must be freed from RAM!"
    );

    // Transparent lazy reload on next access restores the exact marker block!
    let wf_a_reloaded = mgr.get_or_create(Some("world_a"), None);
    assert!(
        *wf_a_reloaded.loaded.read(),
        "world_a must transparently reload on access"
    );
    let w = wf_a_reloaded.world.read();
    assert_eq!(w.palette.vis(w.get_id(5, 70, 5)).base_name, "gold_block");

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn test_snapshots_and_crash_recovery_roundtrip() {
    let tmp =
        std::env::temp_dir().join(format!("ouranix_snap_recovery_test_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let mods = Arc::new(crate::lock_order::ModsRwLock::new(
        crate::mods::ModRegistry::init_with_auto_mc_jar(assets.clone(), tmp.join("mods"), false),
    ));

    // Session 1: build v1, take manual snapshot, mutate to v2, run autosave, then simulate crash (no mark_clean_shutdown!)
    {
        let mgr = WorkflowManager::init(assets.clone(), tmp.join("projects"), mods.clone());
        assert!(mgr.get_crash_recovery().is_none());
        let wf = mgr.get_or_create(Some("castle"), Some("Castle"));
        {
            let mut w = wf.world.write();
            let stone = w.palette.get_or_insert("stone_bricks");
            w.begin_tx("v1", false);
            w.set_id(0, 64, 0, stone);
            w.commit_tx();
        }
        let snap1 = mgr
            .create_snapshot(Some("castle"), "城墙初版", "manual")
            .unwrap();
        assert_eq!(snap1.non_air_blocks, 1);
        {
            let mut w = wf.world.write();
            let gold = w.palette.get_or_insert("gold_block");
            w.begin_tx("v2", false);
            w.set_id(1, 64, 0, gold);
            w.commit_tx();
        }
        *wf.updated_at.write() = 1;
        assert_eq!(mgr.run_idle_autosave_pass(0), 1);

        // Restore snap1 -> reverts gold_block while creating a pre_restore safety snapshot!
        let (_, restored, _) = mgr.restore_snapshot(Some("castle"), &snap1.id).unwrap();
        assert_eq!(restored.label, "城墙初版");
        assert_eq!(wf.world.read().get_id(1, 64, 0), 0);
        assert!(mgr.list_snapshots(Some("castle")).len() >= 2);
        // Drop mgr WITHOUT calling mark_clean_shutdown() to simulate process crash!
    }

    // Session 2: restarts and detects crash recovery candidate from previous session!
    {
        let mgr2 = WorkflowManager::init(assets.clone(), tmp.join("projects"), mods.clone());
        let rec = mgr2
            .get_crash_recovery()
            .expect("Should detect ungraceful shutdown recovery candidate");
        assert_eq!(rec.world_id, "castle");
        let (wf_rec, dirty) = mgr2.apply_crash_recovery().unwrap();
        assert_eq!(wf_rec.id, "castle");
        assert!(!dirty.is_empty());
        assert!(mgr2.get_crash_recovery().is_none());
        // Graceful shutdown clears flag so session 3 shows NO recovery prompt!
        mgr2.mark_clean_shutdown();
    }

    // Session 3: clean restart -> zero crash recovery prompt!
    {
        let mgr3 = WorkflowManager::init(assets.clone(), tmp.join("projects"), mods.clone());
        assert!(mgr3.get_crash_recovery().is_none());
    }

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn test_safe_mode_isolates_corrupted_worlds_without_blocking_boot() {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let tmp = std::env::temp_dir().join(format!("ouranix_safe_mode_test_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    let proj_dir = tmp.join("projects");
    fs::create_dir_all(&proj_dir).unwrap();
    let mods = Arc::new(crate::lock_order::ModsRwLock::new(
        crate::mods::ModRegistry::init_safe_mode(assets.clone(), tmp.join("mods")),
    ));

    // Save 1 healthy world first
    {
        let mgr = WorkflowManager::init(assets.clone(), proj_dir.clone(), mods.clone());
        let wf = mgr.get_or_create(Some("healthy_keep"), Some("Healthy Keep"));
        {
            let mut w = wf.world.write();
            let st = w.palette.get_or_insert("stone_bricks");
            w.set_id(0, 64, 0, st);
        }
        mgr.save_workflow(Some("healthy_keep")).unwrap();
        mgr.mark_clean_shutdown();
    }

    // Plant corrupted files: invalid .ouranix, truncated .json, corrupted .session_state.json
    fs::write(proj_dir.join("corrupted_bin.ouranix"), b"CORRUPTED_BYTES").unwrap();
    fs::write(
        proj_dir.join("corrupted_bin.json"),
        r#"{"id":"corrupted_bin","title":"Broken","min_y_limit":-64,"max_y_limit":320,"spawn":[0,64,0],"chunk_count":1,"non_air_blocks":5,"saved_at":100}"#,
    )
    .unwrap();
    fs::write(proj_dir.join("corrupted_meta.json"), b"{bad json").unwrap();
    fs::write(proj_dir.join(".session_state.json"), b"not json").unwrap();

    // Boot in Safe Mode: must succeed, isolate corrupted files, keep healthy_keep intact, and activate fresh default!
    let mgr_safe =
        WorkflowManager::init_with_safe_mode(assets.clone(), proj_dir.clone(), mods.clone(), true);
    assert!(mgr_safe.is_safe_mode());
    let corrupted = mgr_safe.corrupted_worlds();
    assert!(
        corrupted.len() >= 3,
        "Expected >= 3 corrupted files reported, got {:?}",
        corrupted
    );
    assert_eq!(*mgr_safe.active_id.read(), "default");
    let summaries = mgr_safe.list_summaries();
    assert!(
        summaries.iter().any(|s| s.id == "healthy_keep"),
        "Healthy world must stay available alongside corrupted ones"
    );
    assert!(
        !summaries.iter().any(|s| s.id == "corrupted_bin"),
        "Unrecoverable corrupted world must be skipped cleanly"
    );

    let _ = fs::remove_dir_all(&tmp);
}
