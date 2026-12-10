use ouranix::export_mca::{encode_varints, pack_litematica_block_states};
use ouranix::import_world::{
    decode_varints, transform_block_spec, transform_local_xz, unpack_litematica_block_states,
};
use ouranix::io_guard::{is_windows_reserved_name, validate_single_filename};
use ouranix::library::apply_palette_remap;
use ouranix::projects::sanitize_world_id;
use proptest::prelude::*;
use std::collections::HashMap;

fn arb_facing() -> impl Strategy<Value = &'static str> {
    prop_oneof![Just("north"), Just("south"), Just("east"), Just("west"),]
}

fn arb_axis() -> impl Strategy<Value = &'static str> {
    prop_oneof![Just("x"), Just("y"), Just("z")]
}

fn arb_stair_shape() -> impl Strategy<Value = &'static str> {
    prop_oneof![
        Just("straight"),
        Just("inner_left"),
        Just("inner_right"),
        Just("outer_left"),
        Just("outer_right"),
    ]
}

fn arb_rail_shape() -> impl Strategy<Value = &'static str> {
    prop_oneof![
        Just("north_south"),
        Just("east_west"),
        Just("ascending_east"),
        Just("ascending_west"),
        Just("ascending_north"),
        Just("ascending_south"),
        Just("south_east"),
        Just("south_west"),
        Just("north_west"),
        Just("north_east"),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 256,
        failure_persistence: None,
        ..ProptestConfig::default()
    })]

    #[test]
    fn prop_transform_local_xz_four_rotations_and_double_mirrors_are_identity(
        w in 1i32..=128,
        d in 1i32..=128,
        frac_x in 0usize..10_000,
        frac_z in 0usize..10_000,
    ) {
        let x = (frac_x as i32) % w;
        let z = (frac_z as i32) % d;

        // 4 consecutive 90° clockwise rotations return to original (x, z)
        let (x1, z1) = transform_local_xz(x, z, w, d, 1, false, false);
        prop_assert!((0..d).contains(&x1) && (0..w).contains(&z1));
        let (x2, z2) = transform_local_xz(x1, z1, d, w, 1, false, false);
        prop_assert!((0..w).contains(&x2) && (0..d).contains(&z2));
        let (x3, z3) = transform_local_xz(x2, z2, w, d, 1, false, false);
        prop_assert!((0..d).contains(&x3) && (0..w).contains(&z3));
        let (x4, z4) = transform_local_xz(x3, z3, d, w, 1, false, false);
        prop_assert_eq!((x4, z4), (x, z));

        // 2x 90° CW equals 180° CW
        prop_assert_eq!((x2, z2), transform_local_xz(x, z, w, d, 2, false, false));
        // 3x 90° CW equals 270° CW
        prop_assert_eq!((x3, z3), transform_local_xz(x, z, w, d, 3, false, false));

        // Mirror X twice = identity
        let (mx1, mz1) = transform_local_xz(x, z, w, d, 0, true, false);
        let (mx2, mz2) = transform_local_xz(mx1, mz1, w, d, 0, true, false);
        prop_assert_eq!((mx2, mz2), (x, z));

        // Mirror Z twice = identity
        let (zx1, zz1) = transform_local_xz(x, z, w, d, 0, false, true);
        let (zx2, zz2) = transform_local_xz(zx1, zz1, w, d, 0, false, true);
        prop_assert_eq!((zx2, zz2), (x, z));
    }

    #[test]
    fn prop_transform_block_spec_stairs_group_laws(
        facing in arb_facing(),
        half in prop_oneof![Just("top"), Just("bottom")],
        shape in arb_stair_shape(),
        waterlogged in prop_oneof![Just("true"), Just("false")],
    ) {
        let spec = format!(
            "minecraft:oak_stairs[facing={facing},half={half},shape={shape},waterlogged={waterlogged}]"
        );
        // 4x clockwise 90° rotation = identity
        let r1 = transform_block_spec(&spec, 1, false, false);
        let r2 = transform_block_spec(&r1, 1, false, false);
        let r3 = transform_block_spec(&r2, 1, false, false);
        let r4 = transform_block_spec(&r3, 1, false, false);
        prop_assert_eq!(r4, spec.clone());
        prop_assert_eq!(r2, transform_block_spec(&spec, 2, false, false));

        // 2x mirror_x = identity
        let mx1 = transform_block_spec(&spec, 0, true, false);
        let mx2 = transform_block_spec(&mx1, 0, true, false);
        prop_assert_eq!(mx2, spec.clone());

        // 2x mirror_z = identity
        let mz1 = transform_block_spec(&spec, 0, false, true);
        let mz2 = transform_block_spec(&mz1, 0, false, true);
        prop_assert_eq!(mz2, spec);
    }

    #[test]
    fn prop_transform_block_spec_rails_and_logs_group_laws(
        rail_shape in arb_rail_shape(),
        axis in arb_axis(),
        rotation in 0u8..16,
    ) {
        for spec in [
            format!("minecraft:rail[shape={rail_shape}]"),
            format!("minecraft:oak_log[axis={axis}]"),
            format!("minecraft:oak_sign[rotation={rotation}]"),
        ] {
            let r4 = (0..4).fold(spec.clone(), |acc, _| transform_block_spec(&acc, 1, false, false));
            prop_assert_eq!(r4, spec.clone());
            let mx2 = transform_block_spec(&transform_block_spec(&spec, 0, true, false), 0, true, false);
            prop_assert_eq!(mx2, spec.clone());
            let mz2 = transform_block_spec(&transform_block_spec(&spec, 0, false, true), 0, false, true);
            prop_assert_eq!(mz2, spec);
        }
    }

    #[test]
    fn prop_varint_encode_decode_roundtrip(
        values in prop::collection::vec(0u32..=2_000_000u32, 0..256),
    ) {
        let encoded = encode_varints(&values);
        let decoded = decode_varints(&encoded, values.len());
        prop_assert_eq!(decoded, values);
    }

    #[test]
    fn prop_litematica_cross_u64_bitpack_roundtrip(
        palette_len in 2usize..=1025,
        raw_vals in prop::collection::vec(0u32..4096u32, 1..300),
    ) {
        let indices: Vec<u32> = raw_vals.into_iter().map(|v| v % (palette_len as u32)).collect();
        let (bits, packed) = pack_litematica_block_states(&indices, palette_len);
        prop_assert!((2..=12).contains(&bits));
        let unpacked = unpack_litematica_block_states(&packed, bits, indices.len());
        prop_assert_eq!(unpacked, indices);
    }

    #[test]
    fn prop_apply_palette_remap_preserves_all_blockstate_properties(
        facing in arb_facing(),
        half in prop_oneof![Just("top"), Just("bottom")],
        waterlogged in prop_oneof![Just("true"), Just("false")],
        lit in prop_oneof![Just("true"), Just("false")],
    ) {
        let props = format!("[facing={facing},half={half},lit={lit},waterlogged={waterlogged}]");
        let spec = format!("minecraft:oak_stairs{props}");
        let mut remap = HashMap::new();
        remap.insert("oak_stairs".to_string(), "spruce_stairs".to_string());
        let out = apply_palette_remap(&spec, &remap);
        prop_assert_eq!(out, format!("minecraft:spruce_stairs{props}"));
    }

    #[test]
    fn prop_sanitize_world_id_never_produces_traversal_or_reserved_names(
        raw in "\\PC{0,120}",
    ) {
        let clean = sanitize_world_id(&raw);
        prop_assert!(!clean.is_empty());
        prop_assert!(clean.len() <= 49);
        prop_assert!(!clean.contains(".."));
        prop_assert!(!clean.contains('/'));
        prop_assert!(!clean.contains('\\'));
        prop_assert!(!clean.contains(':'));
        prop_assert!(!clean.contains('\0'));
        prop_assert!(clean.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_'));
        prop_assert!(!is_windows_reserved_name(&clean));
        prop_assert!(validate_single_filename(&clean).is_ok());
    }
}
