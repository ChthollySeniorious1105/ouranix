use super::*;
use std::path::Path;

#[test]
fn test_tx_escalation_and_block_entity_undo_redo() {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let mut w = World::new(&assets);
    let stone = w.palette.get_or_insert("stone");
    let gold = w.palette.get_or_insert("gold_block");
    let sign = w.palette.get_or_insert("oak_sign");

    // Pre-existing blocks and block entity BEFORE the escalating transaction
    w.set_id(0, 64, 0, stone);
    w.set_id(1, 64, 0, sign);
    let orig_be = BlockEntityData {
        kind: "sign".into(),
        front_lines: vec![
            "Before".into(),
            "Line2".into(),
            String::new(),
            String::new(),
        ],
        back_lines: vec![String::new(); 4],
        text_color: "black".into(),
        glowing: false,
        patterns: Vec::new(),
        items: Vec::new(),
        custom_name: Some("OldSign".into()),
        skull: None,
        align_items_to_bottom: false,
        copycat: None,
        ..Default::default()
    };
    w.set_block_entity(1, 64, 0, orig_be.clone());

    // Start a non-massive transaction (expect_massive = false) that crosses MAX_BLOCK_DELTAS (160_000)
    w.begin_tx("massive_escalate", false);
    // Modify pre-existing block + erase pre-existing block entity + place a new block entity
    w.set_id(0, 64, 0, gold);
    w.set_id(1, 64, 0, 0); // removes orig_be
    w.set_id(2, 64, 0, sign);
    let new_be = BlockEntityData {
        kind: "sign".into(),
        front_lines: vec!["After".into(), String::new(), String::new(), String::new()],
        back_lines: vec![String::new(); 4],
        text_color: "gold".into(),
        glowing: true,
        patterns: Vec::new(),
        items: Vec::new(),
        custom_name: Some("NewSign".into()),
        skull: None,
        align_items_to_bottom: false,
        copycat: None,
        ..Default::default()
    };
    w.set_block_entity(2, 64, 0, new_be.clone());

    // Write 160_200 blocks across multiple chunks (45 * 45 * 80 = 162_000 > MAX_BLOCK_DELTAS)
    for dy in 0..80 {
        for dz in 0..45 {
            for dx in 0..45 {
                w.set_id(dx + 10, 10 + dy, dz + 10, gold);
            }
        }
    }
    assert!(
        w.tx_use_snapshots,
        "Expected transaction to escalate to snapshots"
    );
    w.commit_tx();

    assert_eq!(w.get_id(0, 64, 0), gold);
    assert_eq!(w.get_id(1, 64, 0), 0);
    assert!(!w.block_entities.contains_key(&(1, 64, 0)));
    assert_eq!(
        w.block_entities
            .get(&(2, 64, 0))
            .unwrap()
            .custom_name
            .as_deref(),
        Some("NewSign")
    );
    assert_eq!(w.get_id(10, 10, 10), gold);
    assert_eq!(w.get_id(54, 89, 54), gold);

    // Undo MUST restore exact pre-tx state (including blocks touched BEFORE escalation + block entities!)
    let undone = w.undo();
    assert!(undone.is_some());
    assert_eq!(
        w.get_id(0, 64, 0),
        stone,
        "Pre-escalation overwrite must undo cleanly"
    );
    assert_eq!(
        w.get_id(1, 64, 0),
        sign,
        "Pre-escalation erase must undo cleanly"
    );
    assert_eq!(w.get_id(2, 64, 0), 0);
    assert_eq!(w.get_id(10, 10, 10), 0);
    assert_eq!(w.get_id(54, 89, 54), 0);
    assert_eq!(
        w.block_entities.get(&(1, 64, 0)).unwrap().front_lines[0],
        "Before"
    );
    assert!(!w.block_entities.contains_key(&(2, 64, 0)));

    // Redo MUST restore exact post-tx state
    let redone = w.redo();
    assert!(redone.is_some());
    assert_eq!(w.get_id(0, 64, 0), gold);
    assert_eq!(w.get_id(1, 64, 0), 0);
    assert_eq!(w.get_id(54, 89, 54), gold);
    assert!(!w.block_entities.contains_key(&(1, 64, 0)));
    assert_eq!(
        w.block_entities.get(&(2, 64, 0)).unwrap().front_lines[0],
        "After"
    );

    // Block-entity-only delta transaction (no block ID change) must also Undo/Redo cleanly
    w.begin_tx("be_only", false);
    let edited_be = BlockEntityData {
        front_lines: vec!["Edited".into(), String::new(), String::new(), String::new()],
        ..new_be
    };
    w.set_block_entity(2, 64, 0, edited_be);
    w.commit_tx();
    assert_eq!(
        w.block_entities.get(&(2, 64, 0)).unwrap().front_lines[0],
        "Edited"
    );
    assert!(w.undo().is_some());
    assert_eq!(
        w.block_entities.get(&(2, 64, 0)).unwrap().front_lines[0],
        "After"
    );
    assert!(w.redo().is_some());
    assert_eq!(
        w.block_entities.get(&(2, 64, 0)).unwrap().front_lines[0],
        "Edited"
    );

    // Full-state Undo/Redo for Display Entities & Biomes!
    let cherry = w.get_or_insert_biome("minecraft:cherry_grove");
    let plains = w.get_or_insert_biome("minecraft:plains");
    w.begin_tx("de_and_biome", false);
    w.set_biome(0, 0, cherry);
    w.push_display_entity(DisplayEntity {
        id: "de-undo-1".into(),
        kind: "text_display".into(),
        pos: [0.5, 66.0, 0.5],
        scale: [1.0, 1.0, 1.0],
        yaw: 0.0,
        pitch: 0.0,
        roll: 0.0,
        translation: [0.0, 0.0, 0.0],
        block_spec: String::new(),
        item_id: String::new(),
        text: "UndoMe".into(),
        text_color: "gold".into(),
        bold: true,
        background: 0x40000000,
        billboard: "center".into(),
        bright: true,
        view_range: 2.0,
        glow_color: None,
        tag: "undo".into(),
    });
    w.commit_tx();
    assert_eq!(w.display_entities.len(), 1);
    assert_eq!(w.chunks.get(&(0, 0)).unwrap().get_biome_local(0, 0), cherry);

    assert!(w.undo().is_some());
    assert!(
        w.display_entities.is_empty(),
        "Display Entity must undo cleanly"
    );
    assert_eq!(
        w.chunks.get(&(0, 0)).unwrap().get_biome_local(0, 0),
        plains,
        "Biome must undo cleanly"
    );

    assert!(w.redo().is_some());
    assert_eq!(
        w.display_entities.len(),
        1,
        "Display Entity must redo cleanly"
    );
    assert_eq!(
        w.chunks.get(&(0, 0)).unwrap().get_biome_local(0, 0),
        cherry,
        "Biome must redo cleanly"
    );
}

#[test]
fn test_world_tx_rollback_after_simulated_panic() {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let mut w = World::new(&assets);
    let stone = w.palette.get_or_insert("stone");
    let gold = w.palette.get_or_insert("gold_block");

    // Committed baseline transaction
    w.begin_tx("baseline", false);
    w.set_id(0, 64, 0, stone);
    w.commit_tx();
    let undo_before = w.undo_stack.len();
    assert_eq!(undo_before, 1);

    // Simulated mid-op panic inside delta transaction (never calls commit_tx)
    w.begin_tx("panicked_delta_op", false);
    w.set_id(0, 64, 0, gold);
    w.set_id(5, 70, 5, gold);
    w.push_display_entity(DisplayEntity {
        id: "panic-de".into(),
        kind: "block_display".into(),
        pos: [1.0, 65.0, 1.0],
        scale: [1.0, 1.0, 1.0],
        yaw: 0.0,
        pitch: 0.0,
        roll: 0.0,
        translation: [0.0, 0.0, 0.0],
        block_spec: "minecraft:gold_block".into(),
        item_id: String::new(),
        text: String::new(),
        text_color: "white".into(),
        bold: false,
        background: 0,
        billboard: "fixed".into(),
        bright: true,
        view_range: 1.0,
        glow_color: None,
        tag: String::new(),
    });
    assert!(w.has_active_tx());

    let dirty = w.rollback_active_tx();
    assert!(!dirty.is_empty());
    assert!(!w.has_active_tx());
    assert_eq!(w.get_id(0, 64, 0), stone, "Original block must be restored");
    assert_eq!(w.get_id(5, 70, 5), 0, "Partial block must be removed");
    assert!(
        w.display_entities.is_empty(),
        "Partial display entity must be removed"
    );
    assert_eq!(
        w.undo_stack.len(),
        undo_before,
        "Undo stack must remain uncorrupted"
    );

    // Simulated mid-op panic inside massive snapshot transaction
    w.begin_tx("panicked_snapshot_op", true);
    w.set_id(0, 64, 0, gold);
    w.set_id(32, 64, 32, gold);
    assert!(w.has_active_tx());
    let _ = w.rollback_active_tx();
    assert_eq!(w.get_id(0, 64, 0), stone);
    assert_eq!(w.get_id(32, 64, 32), 0);
    assert_eq!(w.undo_stack.len(), undo_before);
}

#[test]
fn test_world_info_reports_exact_bounds_real_counts_and_pedestal_strip() {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let mut w = World::new(&assets);
    let empty = w.info();
    assert_eq!(empty.non_air_blocks, 0);
    assert_eq!(
        empty.unique_states, 0,
        "Empty world must report 0 unique_states"
    );
    assert_eq!(
        empty.unique_biomes, 0,
        "Empty world must report 0 unique_biomes"
    );
    assert!(empty.bounds.is_none());

    // Small build straddling x=-5..=5 must report exact 11-wide bounds (NOT 32x16x16 chunk bounds!)
    let stone = w.palette.get_or_insert("stone");
    let grass = w.palette.get_or_insert("grass_block");
    let oak = w.palette.get_or_insert("oak_planks");
    for y in 48..63 {
        for z in -5..=5 {
            for x in -5..=5 {
                w.set_id(x, y, z, stone);
            }
        }
    }
    for z in -5..=5 {
        for x in -5..=5 {
            w.set_id(x, 63, z, grass);
        }
    }
    w.set_id(0, 64, 0, oak);
    w.set_id(2, 66, -1, oak);

    let info = w.info();
    let b = info.bounds.expect("populated bounds");
    assert_eq!(
        (b.min_x, b.max_x, b.min_y, b.max_y, b.min_z, b.max_z),
        (-5, 5, 48, 66, -5, 5)
    );
    assert_eq!(info.unique_states, 3, "Only 3 block states actually used");
    assert_eq!(
        info.unique_biomes, 1,
        "Only 1 default biome present across populated chunks"
    );

    let stripped = w
        .export_bounds_without_pedestal(None)
        .expect("pedestal stripped bounds");
    assert_eq!(
        stripped[1], 63,
        "15-layer subsurface stone slab (y=48..62) must be stripped while keeping y=63 surface"
    );
    assert_eq!(stripped[4], 66);
}

#[test]
fn test_giant_2m_block_fill_never_evicts_itself_and_undoes_cleanly() {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let mut w = World::new_with_auto_mc_jar(&assets, false);
    let grass = w.palette.get_or_insert("grass_block");
    let gold = w.palette.get_or_insert("gold_block");
    let sign = w.palette.get_or_insert("oak_sign[rotation=0]");

    // 1. Seed pre-existing blocks (both inside & outside the 2M fill region) + a BlockEntity inside it
    w.begin_tx("seed_1", false);
    for x in -4..=4 {
        for z in -4..=4 {
            w.set_id(x, 64, z, grass);
        }
    }
    w.set_id(5, 70, 5, sign);
    w.set_block_entity(
        5,
        70,
        5,
        BlockEntityData {
            kind: "sign".into(),
            front_lines: vec!["Pre-2M".into(), String::new(), String::new(), String::new()],
            ..Default::default()
        },
    );
    w.commit_tx();

    w.begin_tx("seed_2", false);
    w.set_id(-10, 64, -10, gold);
    w.commit_tx();
    assert_eq!(w.undo_stack.len(), 2);

    let pre_fill_sha = crate::recipe::compute_world_voxel_sha256(&w);
    let pre_fill_non_air = w.info().non_air_blocks;

    // 2. Deliberately set a tiny undo byte cap (64 bytes, far smaller than the 2M fill snapshot!)
    //    to verify older history may be trimmed WITHOUT ever evicting the 2M fill itself!
    w.max_undo_bytes = 64;

    // 3. Execute a real 2,000,000-block fill_box (200 x 50 x 200 = 2,000,000 blocks!)
    let dirty = crate::ops::op_fill_box(
        &mut w,
        &serde_json::json!({
            "x0": 0, "y0": 64, "z0": 0,
            "x1": 199, "y1": 113, "z1": 199,
            "block": "stone_bricks",
            "label": "giant_2m_fill"
        }),
    )
    .expect("2M fill_box must succeed");
    assert!(!dirty.is_empty());
    assert!(
        w.info().non_air_blocks >= 2_000_000,
        "Expected >= 2,000,000 non-air blocks, got {}",
        w.info().non_air_blocks
    );
    assert_eq!(
        w.undo_stack.len(),
        1,
        "Single giant edit must evict older history under tight budget while NEVER evicting itself"
    );
    assert_eq!(w.undo_stack[0].label(), "giant_2m_fill");

    // 4. Undo MUST restore exact pre-fill world voxel SHA-256 + BlockEntity + outside landmarks
    let (undone_lbl, undo_dirty) = w.undo().expect("2M fill must undo cleanly");
    assert_eq!(undone_lbl, "giant_2m_fill");
    assert!(!undo_dirty.is_empty());
    assert_eq!(w.info().non_air_blocks, pre_fill_non_air);
    assert_eq!(
        crate::recipe::compute_world_voxel_sha256(&w),
        pre_fill_sha,
        "Undo after 2M-block fill must restore bit-identical world SHA-256"
    );
    assert_eq!(
        w.block_entities.get(&(5, 70, 5)).unwrap().front_lines[0],
        "Pre-2M"
    );
    assert_eq!(w.get_id(-10, 64, -10), gold);

    // 5. Redo MUST cleanly re-apply all 2,000,000 blocks
    let (redone_lbl, _) = w.redo().expect("2M fill must redo cleanly");
    assert_eq!(redone_lbl, "giant_2m_fill");
    assert!(w.info().non_air_blocks >= 2_000_000);
}
