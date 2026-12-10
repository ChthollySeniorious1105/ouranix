//! Pure, stateless binary & orientation codecs shared by Ouranix importers and exporters:
//! - Sponge `.schem` VarInt encode/decode
//! - Litematica cross-`u64` tightly straddling `BlockStates` bit-packing/unpacking
//! - Blockstate orientation transform (`facing`, `axis`, `rotation`, `hinge`, stair/rail `shape`)
//!   and local `(x, z)` coordinate rotation/mirroring.

/// Encode a slice of unsigned 32-bit palette indices as Minecraft Sponge `.schem` VarInt bytes.
pub fn encode_varints(values: &[u32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(values.len());
    for &raw_v in values {
        let mut v = raw_v;
        while (v & !0x7F) != 0 {
            out.push(((v & 0x7F) | 0x80) as u8);
            v >>= 7;
        }
        out.push(v as u8);
    }
    out
}

/// Pack palette indices using Litematica's tightly straddling cross-`u64` bit-packing layout.
/// Returns `(bits_per_entry, packed_i64_longs)`.
pub fn pack_litematica_block_states(indices: &[u32], palette_len: usize) -> (usize, Vec<i64>) {
    let mut bits = 2usize;
    while (1usize << bits) < palette_len.max(1) {
        bits += 1;
    }
    let total_longs = (indices.len() * bits).div_ceil(64);
    let mut packed_u64 = vec![0u64; total_longs.max(1)];
    for (i, &val) in indices.iter().enumerate() {
        let start_bit = i * bits;
        let li = start_bit >> 6;
        let bo = start_bit & 63;
        let v = val as u64;
        packed_u64[li] |= v << bo;
        if bo + bits > 64 {
            packed_u64[li + 1] |= v >> (64 - bo);
        }
    }
    (bits, packed_u64.into_iter().map(|v| v as i64).collect())
}

pub fn decode_varints(data: &[u8], expected: usize) -> Vec<u32> {
    let mut out = Vec::with_capacity(expected.min(4_000_000));
    let mut i = 0usize;
    while i < data.len() && out.len() < expected {
        let mut val: u32 = 0;
        let mut shift = 0u32;
        loop {
            if i >= data.len() {
                break;
            }
            let b = data[i];
            i += 1;
            val |= ((b & 0x7F) as u32) << shift;
            if (b & 0x80) == 0 {
                break;
            }
            shift += 7;
            if shift >= 32 {
                break;
            }
        }
        out.push(val);
    }
    out
}

/// Unpack a Litematica cross-`u64` bit-packed `BlockStates` long array into `count` palette indices.
pub fn unpack_litematica_block_states(longs: &[i64], bits: usize, count: usize) -> Vec<u32> {
    if bits == 0 || bits > 31 || count == 0 || longs.is_empty() {
        return Vec::new();
    }
    let mask = (1u64 << bits) - 1;
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let start_bit = i * bits;
        let li = start_bit >> 6;
        let bo = start_bit & 63;
        if li >= longs.len() {
            break;
        }
        let mut val = (longs[li] as u64) >> bo;
        if bo + bits > 64 && li + 1 < longs.len() {
            val |= (longs[li + 1] as u64) << (64 - bo);
        }
        out.push((val & mask) as u32);
    }
    out
}

// ============================================================================
// Blockstate Orientation Transform (Mirror X/Z + Clockwise Y Rotation 0/90/180/270)
// ============================================================================
pub fn transform_block_spec(spec: &str, turns_cw: i32, mirror_x: bool, mirror_z: bool) -> String {
    let t = turns_cw.rem_euclid(4);
    if t == 0 && !mirror_x && !mirror_z {
        return spec.to_string();
    }
    let Some(idx) = spec.find('[') else {
        return spec.to_string();
    };
    let head = &spec[..idx];
    let inner = spec[idx + 1..].trim_end_matches(']');

    let mut props: Vec<(String, String)> = Vec::new();
    for kv in inner.split(',') {
        if let Some(eq) = kv.find('=') {
            props.push((kv[..eq].trim().to_string(), kv[eq + 1..].trim().to_string()));
        }
    }

    let flip_handedness = mirror_x ^ mirror_z;

    let map_dir_mirror = |d: &str| -> String {
        let mut cur = d;
        if mirror_x {
            cur = match cur {
                "east" => "west",
                "west" => "east",
                other => other,
            };
        }
        if mirror_z {
            cur = match cur {
                "north" => "south",
                "south" => "north",
                other => other,
            };
        }
        cur.to_string()
    };

    let rot_dir_cw = |d: &str, k: i32| -> String {
        let mut cur = d;
        for _ in 0..k {
            cur = match cur {
                "north" => "east",
                "east" => "south",
                "south" => "west",
                "west" => "north",
                other => return other.to_string(),
            };
        }
        cur.to_string()
    };

    let map_key_dir = |k: &str| -> String {
        let m = map_dir_mirror(k);
        rot_dir_cw(&m, t)
    };

    let mut out_props: Vec<(String, String)> = Vec::with_capacity(props.len());
    for (k, v) in props {
        match k.as_str() {
            "facing" => {
                let m = map_dir_mirror(&v);
                out_props.push((k, rot_dir_cw(&m, t)));
            }
            "axis" => {
                let nv = if t % 2 == 1 {
                    match v.as_str() {
                        "x" => "z".to_string(),
                        "z" => "x".to_string(),
                        _ => v,
                    }
                } else {
                    v
                };
                out_props.push((k, nv));
            }
            "north" | "east" | "south" | "west" => {
                out_props.push((map_key_dir(&k), v));
            }
            "rotation" => {
                if let Ok(mut r) = v.parse::<i32>() {
                    if mirror_x {
                        r = (16 - r).rem_euclid(16);
                    }
                    if mirror_z {
                        r = (8 - r).rem_euclid(16);
                    }
                    r = (r + t * 4).rem_euclid(16);
                    out_props.push((k, r.to_string()));
                } else {
                    out_props.push((k, v));
                }
            }
            "hinge" if flip_handedness => {
                let nv = match v.as_str() {
                    "left" => "right".to_string(),
                    "right" => "left".to_string(),
                    _ => v,
                };
                out_props.push((k, nv));
            }
            "shape" => {
                let nv = if let Some(rest) = v.strip_prefix("ascending_") {
                    format!("ascending_{}", map_key_dir(rest))
                } else if matches!(
                    v.as_str(),
                    "north_east" | "north_west" | "south_east" | "south_west"
                ) {
                    let (a, b) = v.split_once('_').unwrap_or(("north", "east"));
                    let ta = map_key_dir(a);
                    let tb = map_key_dir(b);
                    let ns = if ta == "north" || ta == "south" {
                        ta.as_str()
                    } else {
                        tb.as_str()
                    };
                    let ew = if ta == "east" || ta == "west" {
                        ta.as_str()
                    } else {
                        tb.as_str()
                    };
                    format!("{ns}_{ew}")
                } else if matches!(v.as_str(), "north_south" | "east_west") && t % 2 == 1 {
                    if v == "north_south" {
                        "east_west".to_string()
                    } else {
                        "north_south".to_string()
                    }
                } else if flip_handedness {
                    match v.as_str() {
                        "inner_left" => "inner_right".to_string(),
                        "inner_right" => "inner_left".to_string(),
                        "outer_left" => "outer_right".to_string(),
                        "outer_right" => "outer_left".to_string(),
                        _ => v,
                    }
                } else {
                    v
                };
                out_props.push((k, nv));
            }
            _ => out_props.push((k, v)),
        }
    }

    out_props.sort_by(|a, b| a.0.cmp(&b.0));
    let joined: Vec<String> = out_props
        .into_iter()
        .map(|(k, v)| format!("{}={}", k, v))
        .collect();
    format!("{}[{}]", head, joined.join(","))
}

#[inline]
pub fn transform_local_xz(
    x: i32,
    z: i32,
    w: i32,
    d: i32,
    turns_cw: i32,
    mirror_x: bool,
    mirror_z: bool,
) -> (i32, i32) {
    let mx = if mirror_x { w - 1 - x } else { x };
    let mz = if mirror_z { d - 1 - z } else { z };
    match turns_cw.rem_euclid(4) {
        1 => (d - 1 - mz, mx),
        2 => (w - 1 - mx, d - 1 - mz),
        3 => (mz, w - 1 - mx),
        _ => (mx, mz),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_varint_and_litematica_bitpack_roundtrip() {
        let vals = vec![0u32, 1, 127, 128, 255, 16384, 65535];
        let enc = encode_varints(&vals);
        assert_eq!(decode_varints(&enc, vals.len()), vals);

        let indices: Vec<u32> = (0..100).map(|i| (i * 7) % 19).collect();
        let (bits, packed) = pack_litematica_block_states(&indices, 19);
        assert_eq!(bits, 5);
        assert_eq!(
            unpack_litematica_block_states(&packed, bits, indices.len()),
            indices
        );
    }

    #[test]
    fn test_transform_block_spec_and_local_xz_four_quarter_turns_identity() {
        let orig = "minecraft:oak_stairs[facing=north,half=bottom,shape=inner_left]";
        let mut s = orig.to_string();
        for _ in 0..4 {
            s = transform_block_spec(&s, 1, false, false);
        }
        assert_eq!(s, orig);
        let mirrored = transform_block_spec(orig, 0, true, false);
        assert!(mirrored.contains("shape=inner_right"));
        assert_eq!(transform_block_spec(&mirrored, 0, true, false), orig);

        let (x1, z1) = transform_local_xz(2, 3, 7, 5, 1, false, false);
        let (x2, z2) = transform_local_xz(x1, z1, 5, 7, 3, false, false);
        assert_eq!((x2, z2), (2, 3));
    }
}
