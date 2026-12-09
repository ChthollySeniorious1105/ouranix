//! Procedural tree skeleton and landscape feature builders (trees, rockeries, waterfalls, paths, bridges).
//!
//! - **Is / Is not**: Deterministic voxel generators mutating an existing `&mut World` transaction;
//!   not a biome terrain generator (see `src/plan_terrain.rs`) and not an erosion pass.
//! - **Must / Must not**: Every generated leaf block MUST carry `[persistent=true]` so foliage never
//!   decays in-game; MUST NOT mutate outside the caller's region bounds or bypass `World` transactions.
//! - **Boundaries & caveats**: Tree heights and canopy radii are clamped to prevent unbounded fills;
//!   trunk/branch coordinates assume the caller verified or flattened the base footprint (`y`).

use crate::world::World;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::f32::consts::PI;

fn j_i32(v: &Value, k: &str, def: i32) -> i32 {
    v.get(k)
        .and_then(|x| x.as_i64().or_else(|| x.as_f64().map(|f| f.round() as i64)))
        .map(|n| n as i32)
        .unwrap_or(def)
}

fn j_f32(v: &Value, k: &str, def: f32) -> f32 {
    v.get(k)
        .and_then(|x| x.as_f64().or_else(|| x.as_i64().map(|i| i as f64)))
        .map(|f| f as f32)
        .unwrap_or(def)
}

fn j_bool(v: &Value, k: &str, def: bool) -> bool {
    v.get(k).and_then(|x| x.as_bool()).unwrap_or(def)
}

fn j_str<'a>(v: &'a Value, k: &str, def: &'a str) -> &'a str {
    v.get(k).and_then(|x| x.as_str()).unwrap_or(def)
}

#[inline]
fn hash3(x: i32, y: i32, z: i32, seed: u32) -> f32 {
    let mut n = (x.wrapping_mul(374761393))
        .wrapping_add(y.wrapping_mul(668265263))
        .wrapping_add(z.wrapping_mul(2147483647u32 as i32))
        .wrapping_add((seed as i32).wrapping_mul(1274126177)) as u32;
    n = (n ^ (n >> 13)).wrapping_mul(1274126177);
    n ^= n >> 16;
    (n & 0x00ff_ffff) as f32 / 16777215.0
}

#[inline]
fn hash2(x: i32, z: i32, seed: u32) -> f32 {
    hash3(x, 17, z, seed)
}

#[inline]
fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[inline]
fn smoothstep(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

fn noise3(x: f32, y: f32, z: f32, seed: u32) -> f32 {
    let xi = x.floor() as i32;
    let yi = y.floor() as i32;
    let zi = z.floor() as i32;
    let xf = smoothstep(x - xi as f32);
    let yf = smoothstep(y - yi as f32);
    let zf = smoothstep(z - zi as f32);

    let c000 = hash3(xi, yi, zi, seed);
    let c100 = hash3(xi + 1, yi, zi, seed);
    let c010 = hash3(xi, yi + 1, zi, seed);
    let c110 = hash3(xi + 1, yi + 1, zi, seed);
    let c001 = hash3(xi, yi, zi + 1, seed);
    let c101 = hash3(xi + 1, yi, zi + 1, seed);
    let c011 = hash3(xi, yi + 1, zi + 1, seed);
    let c111 = hash3(xi + 1, yi + 1, zi + 1, seed);

    let x00 = lerp(c000, c100, xf);
    let x10 = lerp(c010, c110, xf);
    let x01 = lerp(c001, c101, xf);
    let x11 = lerp(c011, c111, xf);
    let y0 = lerp(x00, x10, yf);
    let y1 = lerp(x01, x11, yf);
    lerp(y0, y1, zf)
}

fn fbm3(x: f32, y: f32, z: f32, seed: u32) -> f32 {
    let n1 = noise3(x, y, z, seed);
    let n2 = noise3(
        x * 2.03 + 13.1,
        y * 2.03 - 7.4,
        z * 2.03 + 5.7,
        seed.wrapping_add(101),
    );
    let n3 = noise3(
        x * 4.11 - 3.3,
        y * 4.11 + 9.2,
        z * 4.11 - 11.5,
        seed.wrapping_add(307),
    );
    n1 * 0.56 + n2 * 0.30 + n3 * 0.14
}

fn ensure_persistent_leaf(spec: &str) -> String {
    let s = spec.trim();
    let base = s
        .split('[')
        .next()
        .unwrap_or(s)
        .trim_start_matches("minecraft:");
    if base.ends_with("_leaves") && !s.contains("persistent=") {
        if let Some(idx) = s.find(']') {
            let mut out = String::with_capacity(s.len() + 16);
            out.push_str(&s[..idx]);
            out.push_str(",persistent=true]");
            return out;
        } else {
            return format!("{}[persistent=true]", s);
        }
    }
    s.to_string()
}

fn resolve_y(world: &World, args: &Value, key: &str, x: i32, z: i32, fallback: i32) -> i32 {
    if let Some(v) = args.get(key) {
        if let Some(n) = v.as_i64() {
            return n as i32;
        }
        if let Some(f) = v.as_f64() {
            return f.round() as i32;
        }
    }
    let sy = world.surface_y(x, z, None);
    if sy > world.min_y_limit {
        sy + 1
    } else {
        fallback
    }
}

#[derive(Clone, Copy)]
struct Vec3 {
    x: f32,
    y: f32,
    z: f32,
}

impl Vec3 {
    fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }
    fn quad_bezier(p0: Vec3, pc: Vec3, p1: Vec3, t: f32) -> Vec3 {
        let u = 1.0 - t;
        Vec3::new(
            u * u * p0.x + 2.0 * u * t * pc.x + t * t * p1.x,
            u * u * p0.y + 2.0 * u * t * pc.y + t * t * p1.y,
            u * u * p0.z + 2.0 * u * t * pc.z + t * t * p1.z,
        )
    }
    fn dist(self, o: Vec3) -> f32 {
        ((self.x - o.x).powi(2) + (self.y - o.y).powi(2) + (self.z - o.z).powi(2)).sqrt()
    }
}

/// Normalize bilingual EN/ZH tree species aliases to canonical botanical archetypes.
pub fn normalize_tree_species(raw: &str) -> &'static str {
    let s = raw.trim().to_lowercase();
    if s.contains("bonsai")
        || s.contains("迎客松")
        || s.contains("古松")
        || s.contains("松")
        || s == "pine"
    {
        "bonsai_pine"
    } else if s.contains("willow") || s.contains("柳") {
        "willow"
    } else if s.contains("cherry") || s.contains("sakura") || s.contains("樱") {
        "cherry"
    } else if s.contains("maple") || s.contains("autumn") || s.contains("红枫") || s.contains("枫")
    {
        "maple"
    } else if s.contains("ginkgo") || s.contains("银杏") {
        "ginkgo"
    } else if s.contains("bamboo") || s.contains("竹") {
        "bamboo_grove"
    } else if s.contains("spruce")
        || s.contains("alpine")
        || s.contains("fir")
        || s.contains("云杉")
        || s.contains("冷杉")
    {
        "alpine_spruce"
    } else if s.contains("birch") || s.contains("桦") {
        "birch"
    } else if s.contains("dark_oak") || s.contains("黑橡") {
        "dark_oak"
    } else if s.contains("acacia") || s.contains("金合欢") || s.contains("合欢") {
        "acacia"
    } else if s.contains("jungle") || s.contains("丛林") || s.contains("雨林") {
        "jungle"
    } else if s.contains("mangrove") || s.contains("红树") {
        "mangrove"
    } else if s.contains("pale") || s.contains("苍白") {
        "pale_oak"
    } else if s.contains("palm") || s.contains("棕榈") || s.contains("椰") {
        "palm"
    } else if s.contains("cypress") || s.contains("柏") {
        "cypress"
    } else if s.contains("dead") || s.contains("wither") || s.contains("枯") {
        "dead_tree"
    } else if s.contains("fantasy") || s.contains("magic") || s.contains("奇幻") || s.contains("仙")
    {
        "fantasy"
    } else {
        "oak"
    }
}

struct TreePalette {
    wood: u16,
    twig: u16,
    leaf_main: u16,
    leaf_alt: u16,
    leaf_hi: u16,
    litter_a: u16,
    litter_b: u16,
    moss_block: u16,
    moss_carpet: u16,
    hanging_a: u16,
    hanging_b: u16,
    snow: u16,
}

fn build_tree_palette(world: &mut World, species: &str, args: &Value) -> TreePalette {
    let (d_wood, d_twig, _d_slab, d_lm, d_la, d_lh, d_lit_a, d_lit_b, d_hang_a, d_hang_b) =
        match species {
            "bonsai_pine" => (
                "spruce_wood",
                "spruce_fence",
                "spruce_slab[type=top]",
                "spruce_leaves[persistent=true]",
                "dark_oak_leaves[persistent=true]",
                "azalea_leaves[persistent=true]",
                "moss_carpet",
                "fern",
                "spruce_leaves[persistent=true]",
                "vine[south=true]",
            ),
            "willow" => (
                "oak_wood",
                "oak_fence",
                "oak_slab[type=top]",
                "azalea_leaves[persistent=true]",
                "oak_leaves[persistent=true]",
                "flowering_azalea_leaves[persistent=true]",
                "moss_carpet",
                "short_grass",
                "azalea_leaves[persistent=true]",
                "oak_leaves[persistent=true]",
            ),
            "cherry" => (
                "cherry_wood",
                "cherry_fence",
                "cherry_slab[type=top]",
                "cherry_leaves[persistent=true]",
                "cherry_leaves[persistent=true]",
                "flowering_azalea_leaves[persistent=true]",
                "pink_petals[flower_amount=3]",
                "pink_petals[flower_amount=1]",
                "cherry_leaves[persistent=true]",
                "cherry_leaves[persistent=true]",
            ),
            "maple" => (
                "dark_oak_wood",
                "dark_oak_fence",
                "dark_oak_slab[type=top]",
                "nether_wart_block",
                "red_terracotta",
                "orange_terracotta",
                "red_carpet",
                "orange_carpet",
                "mangrove_leaves[persistent=true]",
                "nether_wart_block",
            ),
            "ginkgo" => (
                "oak_wood",
                "oak_fence",
                "oak_slab[type=top]",
                "yellow_terracotta",
                "birch_leaves[persistent=true]",
                "yellow_wool",
                "yellow_carpet",
                "moss_carpet",
                "birch_leaves[persistent=true]",
                "yellow_terracotta",
            ),
            "alpine_spruce" => (
                "spruce_wood",
                "spruce_fence",
                "spruce_slab[type=bottom]",
                "spruce_leaves[persistent=true]",
                "dark_oak_leaves[persistent=true]",
                "spruce_leaves[persistent=true]",
                "moss_carpet",
                "fern",
                "spruce_leaves[persistent=true]",
                "spruce_leaves[persistent=true]",
            ),
            "birch" => (
                "birch_wood",
                "birch_fence",
                "birch_slab[type=top]",
                "birch_leaves[persistent=true]",
                "oak_leaves[persistent=true]",
                "birch_leaves[persistent=true]",
                "moss_carpet",
                "short_grass",
                "birch_leaves[persistent=true]",
                "birch_leaves[persistent=true]",
            ),
            "dark_oak" => (
                "dark_oak_wood",
                "dark_oak_fence",
                "dark_oak_slab[type=top]",
                "dark_oak_leaves[persistent=true]",
                "oak_leaves[persistent=true]",
                "azalea_leaves[persistent=true]",
                "moss_carpet",
                "fern",
                "dark_oak_leaves[persistent=true]",
                "vine[south=true]",
            ),
            "acacia" => (
                "acacia_wood",
                "acacia_fence",
                "acacia_slab[type=top]",
                "acacia_leaves[persistent=true]",
                "oak_leaves[persistent=true]",
                "acacia_leaves[persistent=true]",
                "short_grass",
                "moss_carpet",
                "acacia_leaves[persistent=true]",
                "acacia_leaves[persistent=true]",
            ),
            "jungle" => (
                "jungle_wood",
                "jungle_fence",
                "jungle_slab[type=top]",
                "jungle_leaves[persistent=true]",
                "oak_leaves[persistent=true]",
                "azalea_leaves[persistent=true]",
                "fern",
                "moss_carpet",
                "vine[south=true]",
                "jungle_leaves[persistent=true]",
            ),
            "mangrove" => (
                "mangrove_wood",
                "mangrove_fence",
                "mangrove_slab[type=top]",
                "mangrove_leaves[persistent=true]",
                "oak_leaves[persistent=true]",
                "azalea_leaves[persistent=true]",
                "moss_carpet",
                "fern",
                "mangrove_leaves[persistent=true]",
                "vine[south=true]",
            ),
            "pale_oak" => (
                "pale_oak_wood",
                "pale_oak_fence",
                "pale_oak_slab[type=top]",
                "pale_oak_leaves[persistent=true]",
                "pale_oak_leaves[persistent=true]",
                "birch_leaves[persistent=true]",
                "moss_carpet",
                "pale_hanging_moss",
                "pale_hanging_moss",
                "pale_oak_leaves[persistent=true]",
            ),
            "palm" => (
                "jungle_wood",
                "jungle_fence",
                "jungle_slab[type=top]",
                "jungle_leaves[persistent=true]",
                "azalea_leaves[persistent=true]",
                "oak_leaves[persistent=true]",
                "short_grass",
                "moss_carpet",
                "jungle_leaves[persistent=true]",
                "jungle_leaves[persistent=true]",
            ),
            "cypress" => (
                "spruce_wood",
                "spruce_fence",
                "spruce_slab[type=top]",
                "spruce_leaves[persistent=true]",
                "dark_oak_leaves[persistent=true]",
                "moss_block",
                "moss_carpet",
                "fern",
                "spruce_leaves[persistent=true]",
                "spruce_leaves[persistent=true]",
            ),
            "dead_tree" => (
                "stripped_dark_oak_wood",
                "dark_oak_fence",
                "dark_oak_slab[type=top]",
                "air",
                "air",
                "air",
                "coarse_dirt",
                "fern",
                "air",
                "air",
            ),
            "fantasy" => (
                "warped_hyphae",
                "warped_fence",
                "warped_slab[type=top]",
                "cherry_leaves[persistent=true]",
                "amethyst_block",
                "flowering_azalea_leaves[persistent=true]",
                "pink_petals[flower_amount=2]",
                "moss_carpet",
                "cave_vines[berries=true]",
                "amethyst_block",
            ),
            _ => (
                "oak_wood",
                "oak_fence",
                "oak_slab[type=top]",
                "oak_leaves[persistent=true]",
                "azalea_leaves[persistent=true]",
                "flowering_azalea_leaves[persistent=true]",
                "moss_carpet",
                "short_grass",
                "oak_leaves[persistent=true]",
                "azalea_leaves[persistent=true]",
            ),
        };

    let wood_spec = args
        .get("log")
        .or_else(|| args.get("wood"))
        .and_then(|v| v.as_str())
        .map(|s| {
            // Convert `*_log` to full-bark `*_wood` automatically when user doesn't specify explicit axis,
            // so organic curved trunks never show ugly pale cut end-grain!
            if s.ends_with("_log") && !s.contains('[') {
                format!("{}_wood", s.trim_end_matches("_log"))
            } else {
                s.to_string()
            }
        })
        .unwrap_or_else(|| d_wood.to_string());

    let custom_leaf = args
        .get("leaves")
        .and_then(|v| v.as_str())
        .map(ensure_persistent_leaf);
    let (auto_alt, auto_hi) = match custom_leaf.as_deref().map(|s| {
        s.split('[')
            .next()
            .unwrap_or(s)
            .trim_start_matches("minecraft:")
    }) {
        Some("oak_leaves") => (
            Some("azalea_leaves[persistent=true]".to_string()),
            Some("flowering_azalea_leaves[persistent=true]".to_string()),
        ),
        Some("spruce_leaves") => (
            Some("dark_oak_leaves[persistent=true]".to_string()),
            Some("azalea_leaves[persistent=true]".to_string()),
        ),
        Some("dark_oak_leaves") => (
            Some("oak_leaves[persistent=true]".to_string()),
            Some("azalea_leaves[persistent=true]".to_string()),
        ),
        Some("birch_leaves") => (
            Some("oak_leaves[persistent=true]".to_string()),
            Some("birch_leaves[persistent=true]".to_string()),
        ),
        Some("cherry_leaves") => (
            Some("cherry_leaves[persistent=true]".to_string()),
            Some("flowering_azalea_leaves[persistent=true]".to_string()),
        ),
        Some("azalea_leaves") => (
            Some("oak_leaves[persistent=true]".to_string()),
            Some("flowering_azalea_leaves[persistent=true]".to_string()),
        ),
        Some("jungle_leaves") | Some("mangrove_leaves") => (
            Some("oak_leaves[persistent=true]".to_string()),
            Some("azalea_leaves[persistent=true]".to_string()),
        ),
        Some("pale_oak_leaves") => (
            Some("pale_oak_leaves[persistent=true]".to_string()),
            Some("birch_leaves[persistent=true]".to_string()),
        ),
        _ => (None, None),
    };
    let lm_spec = custom_leaf.clone().unwrap_or_else(|| d_lm.to_string());
    let la_spec = args
        .get("leaves_alt")
        .and_then(|v| v.as_str())
        .map(ensure_persistent_leaf)
        .or(auto_alt)
        .or_else(|| custom_leaf.clone())
        .unwrap_or_else(|| d_la.to_string());
    let lh_spec = args
        .get("leaves_highlight")
        .and_then(|v| v.as_str())
        .map(ensure_persistent_leaf)
        .or(auto_hi)
        .or(custom_leaf)
        .unwrap_or_else(|| d_lh.to_string());

    let mut g = |s: &str| -> u16 {
        if s == "air" || s.is_empty() {
            0
        } else {
            world.palette.get_or_insert(s)
        }
    };

    TreePalette {
        wood: g(&wood_spec),
        twig: g(d_twig),
        leaf_main: g(&lm_spec),
        leaf_alt: g(&la_spec),
        leaf_hi: g(&lh_spec),
        litter_a: g(d_lit_a),
        litter_b: g(d_lit_b),
        moss_block: g("moss_block"),
        moss_carpet: g("moss_carpet"),
        hanging_a: g(d_hang_a),
        hanging_b: g(d_hang_b),
        snow: g("snow[layers=1]"),
    }
}

/// Draw a smooth, organic, 6-connected tapered 3D Bezier wood limb (zero diagonal floating wood!).
struct WoodCurve {
    p0: Vec3,
    pc: Vec3,
    p1: Vec3,
    r0: f32,
    r1: f32,
}

fn draw_wood_curve(
    world: &mut World,
    curve: WoodCurve,
    wood_id: u16,
    twig_id: u16,
    wood_cells: &mut HashSet<(i32, i32, i32)>,
) -> usize {
    let WoodCurve { p0, pc, p1, r0, r1 } = curve;
    let approx_len = (p0.dist(pc) + pc.dist(p1)).max(1.0);
    let steps = (approx_len * 3.0).ceil() as i32;
    let mut placed = 0usize;
    let mut prev: Option<(i32, i32, i32)> = None;

    for i in 0..=steps {
        let t = i as f32 / steps.max(1) as f32;
        let pt = Vec3::quad_bezier(p0, pc, p1, t);
        let r = lerp(r0, r1, t);
        let ix = pt.x.round() as i32;
        let iy = pt.y.round() as i32;
        let iz = pt.z.round() as i32;

        // Guarantee 6-connected core spine between consecutive samples so diagonal branches NEVER float!
        if let Some((px, py, pz)) = prev {
            let mut cx = px;
            let mut cy = py;
            let mut cz = pz;
            while cx != ix || cy != iy || cz != iz {
                if cx != ix {
                    cx += (ix - cx).signum();
                } else if cy != iy {
                    cy += (iy - cy).signum();
                } else if cz != iz {
                    cz += (iz - cz).signum();
                }
                if cy >= world.min_y_limit && cy <= world.max_y_limit {
                    // Keep trunks and main boughs continuous solid `*_wood`; only taper outer twig tips (`t > 0.78`) to fence!
                    let blk = if r < 0.43 && twig_id != 0 && t > 0.78 && r0 < 0.55 {
                        twig_id
                    } else {
                        wood_id
                    };
                    world.set_id(cx, cy, cz, blk);
                    wood_cells.insert((cx, cy, cz));
                    placed += 1;
                }
            }
        }
        prev = Some((ix, iy, iz));

        if r <= 0.55 {
            if iy >= world.min_y_limit && iy <= world.max_y_limit {
                let blk = if r < 0.43 && twig_id != 0 && t > 0.78 && r0 < 0.55 {
                    twig_id
                } else {
                    wood_id
                };
                world.set_id(ix, iy, iz, blk);
                wood_cells.insert((ix, iy, iz));
                placed += 1;
            }
        } else {
            let ri = r.ceil() as i32;
            for dx in -ri..=ri {
                for dy in -ri..=ri {
                    for dz in -ri..=ri {
                        let d2 = (dx * dx + dy * dy + dz * dz) as f32;
                        if d2 <= r * r {
                            let wy = iy + dy;
                            if wy >= world.min_y_limit && wy <= world.max_y_limit {
                                world.set_id(ix + dx, wy, iz + dz, wood_id);
                                wood_cells.insert((ix + dx, wy, iz + dz));
                                placed += 1;
                            }
                        }
                    }
                }
            }
        }
    }
    placed
}

/// Sculpt an airy, layered, noise-organic foliage cloud pad (never a dense lollipop sphere!).
/// Returns number of leaf blocks placed and updates `(min_x, max_x, min_z, max_z)` drip-line bounds.
struct FoliagePadSpec {
    center: [f32; 3],
    radii: [f32; 3],
    porosity: f32,
    flat_underside: bool,
    snow_cap: bool,
    seed: u32,
}

fn place_foliage_pad(
    world: &mut World,
    spec: FoliagePadSpec,
    pal: &TreePalette,
    wood_cells: &HashSet<(i32, i32, i32)>,
    drip_bounds: &mut [i32; 4],
) -> usize {
    let [cx, cy, cz] = spec.center;
    let [rx, ry, rz] = spec.radii;
    let FoliagePadSpec {
        porosity,
        flat_underside,
        snow_cap,
        seed,
        ..
    } = spec;
    if pal.leaf_main == 0 {
        return 0;
    }
    let rx = rx.max(1.2);
    let ry = ry.max(0.9);
    let rz = rz.max(1.2);
    let ix0 = (cx - rx - 1.0).floor() as i32;
    let ix1 = (cx + rx + 1.0).ceil() as i32;
    let iy0 = (cy - ry - 1.0).floor() as i32;
    let iy1 = (cy + ry + 1.0).ceil() as i32;
    let iz0 = (cz - rz - 1.0).floor() as i32;
    let iz1 = (cz + rz + 1.0).ceil() as i32;

    let mut candidates: std::collections::HashMap<(i32, i32, i32), u16> =
        std::collections::HashMap::new();
    for wx in ix0..=ix1 {
        for wz in iz0..=iz1 {
            for wy in iy0..=iy1 {
                if wy < world.min_y_limit || wy > world.max_y_limit {
                    continue;
                }
                if wood_cells.contains(&(wx, wy, wz)) {
                    continue;
                }
                let nx = (wx as f32 - cx) / rx;
                let mut ny = (wy as f32 - cy) / ry;
                if flat_underside && ny < 0.0 {
                    // Sculpted bonsai/oriental flat crisp bottom silhouette!
                    ny *= 1.85;
                }
                let nz = (wz as f32 - cz) / rz;
                let radial = (nx * nx + ny * ny + nz * nz).sqrt();
                let n = noise3(wx as f32 * 0.42, wy as f32 * 0.55, wz as f32 * 0.42, seed);
                let eff = radial + (n - 0.5) * 0.44;
                if eff > 1.0 {
                    continue;
                }
                // Intentional dappled sunlight negative-space cutouts near outer fringe!
                let h = hash3(wx, wy, wz, seed.wrapping_add(57));
                if eff > 0.68 && h < porosity {
                    continue;
                }
                // Height-graded multi-tone botanical palette: shaded bottom -> lush core -> sunlit crown highlight
                let blk = if ny > 0.34 && h < 0.38 {
                    pal.leaf_hi
                } else if (ny < -0.15 && h < 0.45) || h < 0.22 {
                    pal.leaf_alt
                } else {
                    pal.leaf_main
                };
                if world.get_id(wx, wy, wz) == 0 {
                    candidates.insert((wx, wy, wz), blk);
                }
            }
        }
    }
    if candidates.is_empty() {
        return 0;
    }

    // Keep only leaves 6-connected to tree wood / existing canopy so outer porosity never orphans a floating leaf!
    let dirs = [
        (1, 0, 0),
        (-1, 0, 0),
        (0, 1, 0),
        (0, -1, 0),
        (0, 0, 1),
        (0, 0, -1),
    ];
    let mut anchored: HashSet<(i32, i32, i32)> = HashSet::with_capacity(candidates.len());
    let mut queue: std::collections::VecDeque<(i32, i32, i32)> = std::collections::VecDeque::new();
    for &(wx, wy, wz) in candidates.keys() {
        let touches_anchor = dirs.iter().any(|&(dx, dy, dz)| {
            let np = (wx + dx, wy + dy, wz + dz);
            wood_cells.contains(&np) || world.get_id(np.0, np.1, np.2) != 0
        });
        if touches_anchor && anchored.insert((wx, wy, wz)) {
            queue.push_back((wx, wy, wz));
        }
    }
    if queue.is_empty() {
        // Fallback when pad sits slightly above a bough tip: keep only the single main connected component closest to center
        if let Some(&seed_pos) = candidates.keys().min_by(|a, b| {
            let da =
                (a.0 as f32 - cx).powi(2) + (a.1 as f32 - cy).powi(2) + (a.2 as f32 - cz).powi(2);
            let db =
                (b.0 as f32 - cx).powi(2) + (b.1 as f32 - cy).powi(2) + (b.2 as f32 - cz).powi(2);
            da.total_cmp(&db)
        }) {
            anchored.insert(seed_pos);
            queue.push_back(seed_pos);
        }
    }
    while let Some((wx, wy, wz)) = queue.pop_front() {
        for &(dx, dy, dz) in &dirs {
            let np = (wx + dx, wy + dy, wz + dz);
            if candidates.contains_key(&np) && anchored.insert(np) {
                queue.push_back(np);
            }
        }
    }

    let mut placed = 0usize;
    let mut col_top: std::collections::HashMap<(i32, i32), i32> = std::collections::HashMap::new();
    for pos in anchored {
        if let Some(&blk) = candidates.get(&pos) {
            let (wx, wy, wz) = pos;
            world.set_id(wx, wy, wz, blk);
            placed += 1;
            col_top
                .entry((wx, wz))
                .and_modify(|prev| *prev = (*prev).max(wy))
                .or_insert(wy);
            drip_bounds[0] = drip_bounds[0].min(wx);
            drip_bounds[1] = drip_bounds[1].max(wx);
            drip_bounds[2] = drip_bounds[2].min(wz);
            drip_bounds[3] = drip_bounds[3].max(wz);
        }
    }
    if snow_cap {
        for ((wx, wz), ty) in col_top {
            if ty < world.max_y_limit
                && world.get_id(wx, ty + 1, wz) == 0
                && hash2(wx, wz, seed.wrapping_add(991)) < 0.72
            {
                world.set_id(wx, ty + 1, wz, pal.snow);
            }
        }
    }
    placed
}

/// Scatter organic fallen petals, autumn leaves, or mossy understory beneath a tree's drip line.
fn scatter_ground_litter(
    world: &mut World,
    origin: [i32; 3],
    drip: [i32; 4],
    density: f32,
    pal: &TreePalette,
    seed: u32,
) -> usize {
    let [cx, y_base, cz] = origin;
    if pal.litter_a == 0 || drip[0] > drip[1] || drip[2] > drip[3] {
        return 0;
    }
    let rx = ((drip[1] - drip[0]).max(4) as f32 * 0.55).clamp(2.5, 11.0);
    let rz = ((drip[3] - drip[2]).max(4) as f32 * 0.55).clamp(2.5, 11.0);
    let mx = (drip[0] + drip[1]) / 2;
    let mz = (drip[2] + drip[3]) / 2;
    let mut placed = 0usize;

    for wx in (drip[0] - 1)..=(drip[1] + 1) {
        for wz in (drip[2] - 1)..=(drip[3] + 1) {
            if (wx - cx).abs() <= 1 && (wz - cz).abs() <= 1 {
                continue;
            }
            let d = (((wx - mx) as f32 / rx).powi(2) + ((wz - mz) as f32 / rz).powi(2)).sqrt();
            if d > 1.15 {
                continue;
            }
            let h = hash2(wx, wz, seed.wrapping_add(733));
            let prob = density * (1.18 - d).clamp(0.0, 1.0);
            if h >= prob {
                continue;
            }
            // Find local terrain surface near tree base (never place litter up on the canopy itself!)
            let mut surf_y: Option<i32> = None;
            for wy in
                ((y_base - 4).max(world.min_y_limit)..=(y_base + 3).min(world.max_y_limit)).rev()
            {
                let id = world.get_id(wx, wy, wz);
                if id != 0 {
                    let bn = world.palette.vis(id).base_name.as_str();
                    if matches!(
                        bn,
                        "grass_block"
                            | "dirt"
                            | "podzol"
                            | "coarse_dirt"
                            | "moss_block"
                            | "rooted_dirt"
                            | "sand"
                            | "stone"
                    ) {
                        surf_y = Some(wy);
                    }
                    break;
                }
            }
            if let Some(sy) = surf_y
                && sy < world.max_y_limit
                && world.get_id(wx, sy + 1, wz) == 0
            {
                let blk = if h < prob * 0.65 {
                    pal.litter_a
                } else {
                    pal.litter_b
                };
                if blk != 0 {
                    world.set_id(wx, sy + 1, wz, blk);
                    placed += 1;
                }
            }
        }
    }
    placed
}

/// Build an organic swaying Bamboo Grove cluster (`kind="tree", species="bamboo_grove"`).
fn build_bamboo_grove(
    world: &mut World,
    cx: i32,
    y0: i32,
    cz: i32,
    h: i32,
    radius: i32,
    seed: u32,
) -> Value {
    let stalk_plain = world
        .palette
        .get_or_insert("bamboo[age=1,leaves=none,stage=0]");
    let stalk_small = world
        .palette
        .get_or_insert("bamboo[age=1,leaves=small,stage=0]");
    let stalk_large = world
        .palette
        .get_or_insert("bamboo[age=1,leaves=large,stage=0]");
    let podzol = world.palette.get_or_insert("podzol");
    let moss = world.palette.get_or_insert("moss_block");
    let moss_carp = world.palette.get_or_insert("moss_carpet");
    let fern = world.palette.get_or_insert("fern");
    let mossy_cob = world.palette.get_or_insert("mossy_cobblestone");

    let r = radius.clamp(2, 9);
    let mut culms = 0usize;
    let mut blocks = 0usize;

    // Mossy bamboo grove soil floor
    for dx in -r..=r {
        for dz in -r..=r {
            let d = ((dx * dx + dz * dz) as f32).sqrt();
            if d > r as f32 + 0.4 {
                continue;
            }
            let wx = cx + dx;
            let wz = cz + dz;
            let sy = terrain_ground_y(world, wx, wz);
            if (sy - (y0 - 1)).abs() > 4 {
                continue;
            }
            let surf_bn = world
                .palette
                .vis(world.get_id(wx, sy, wz))
                .base_name
                .clone();
            if matches!(
                surf_bn.as_str(),
                "grass_block" | "dirt" | "podzol" | "moss_block"
            ) {
                let n = hash2(wx, wz, seed.wrapping_add(19));
                if n < 0.42 {
                    world.set_id(wx, sy, wz, podzol);
                } else if n < 0.65 {
                    world.set_id(wx, sy, wz, moss);
                }
                if world.get_id(wx, sy + 1, wz) == 0 {
                    let h2 = hash2(wx, wz, seed.wrapping_add(71));
                    let culm_prob = (0.34 * (1.0 - d / (r as f32 + 1.5))).max(0.08);
                    if h2 < culm_prob && (wx + wz).rem_euclid(2) == 0 {
                        let ch = (h as f32 * (0.55 + 0.55 * hash2(wx, wz, seed.wrapping_add(131))))
                            .round() as i32;
                        let ch = ch.clamp(4, 15);
                        for dy in 1..=ch {
                            if sy + dy > world.max_y_limit {
                                break;
                            }
                            let blk = if dy >= ch - 1 {
                                stalk_large
                            } else if dy >= ch - 3 {
                                stalk_small
                            } else {
                                stalk_plain
                            };
                            world.set_id(wx, sy + dy, wz, blk);
                            blocks += 1;
                        }
                        culms += 1;
                    } else if h2 > 0.86 {
                        world.set_id(wx, sy + 1, wz, fern);
                        blocks += 1;
                    } else if h2 > 0.72 {
                        world.set_id(wx, sy + 1, wz, moss_carp);
                        blocks += 1;
                    } else if h2 > 0.67 && d > 1.5 {
                        world.set_id(wx, sy + 1, wz, mossy_cob);
                        blocks += 1;
                    }
                }
            }
        }
    }

    // Guarantee at least 6 lush stalks even on compact flat pads
    if culms < 6 {
        for &(dx, dz) in &[(0, 0), (1, 1), (-1, 1), (1, -1), (-1, -1), (2, 0), (0, -2)] {
            let wx = cx + dx;
            let wz = cz + dz;
            if world.get_id(wx, y0, wz) == 0 {
                let ch = (h - (dx.abs() + dz.abs())).clamp(5, 13);
                for dy in 0..ch {
                    let blk = if dy >= ch - 2 {
                        stalk_large
                    } else if dy >= ch - 4 {
                        stalk_small
                    } else {
                        stalk_plain
                    };
                    world.set_id(wx, y0 + dy, wz, blk);
                    blocks += 1;
                }
                culms += 1;
            }
        }
    }

    json!({
        "kind": "custom_tree",
        "species": "bamboo_grove",
        "origin": [cx, y0, cz],
        "culms": culms,
        "blocks_placed": blocks
    })
}

/// Find true ground/water Y under overhanging tree canopies (skips leaves, logs, wood, fences, plants!).
fn terrain_ground_y(world: &World, x: i32, z: i32) -> i32 {
    let top = world.surface_y(x, z, None);
    for wy in (world.min_y_limit..=top).rev() {
        let id = world.get_id(x, wy, z);
        if id == 0 {
            continue;
        }
        let bn = world.palette.vis(id).base_name.as_str();
        let is_canopy_or_decor = bn.ends_with("_leaves")
            || bn.ends_with("_wood")
            || bn.ends_with("_log")
            || bn.ends_with("_fence")
            || bn.ends_with("_carpet")
            || bn.ends_with("_stained_glass")
            || bn.ends_with("_stained_glass_pane")
            || matches!(
                bn,
                "vine"
                    | "cave_vines"
                    | "pale_hanging_moss"
                    | "short_grass"
                    | "tall_grass"
                    | "fern"
                    | "pink_petals"
                    | "lily_pad"
                    | "sugar_cane"
                    | "bamboo"
                    | "lantern"
                    | "nether_wart_block"
                    | "yellow_terracotta"
                    | "orange_terracotta"
                    | "snow"
            );
        if !is_canopy_or_decor {
            return wy;
        }
    }
    top
}

/// Ground downward cleanly onto real slope/terrain without hanging spider-legs into open void.
fn ground_onto_terrain(world: &mut World, x: i32, y_start: i32, z: i32, blk: u16, max_depth: i32) {
    let mut found_solid = None;
    for dy in 1..=max_depth {
        let wy = y_start - dy;
        if wy < world.min_y_limit {
            break;
        }
        if world.get_id(x, wy, z) != 0 {
            found_solid = Some(wy);
            break;
        }
    }
    if let Some(sy) = found_solid {
        for wy in (sy + 1)..=y_start {
            if world.get_id(x, wy, z) == 0 {
                world.set_id(x, wy, z, blk);
            }
        }
    }
}

/// Master Custom Botanical Tree Generator (replaces legacy lollipop `build_tree`).
/// Supports `kind="tree" | "custom_tree" | "botanical_tree"` with `species` (or `tree_type` / `style` / `kind`).
pub fn build_custom_tree_with_report(world: &mut World, args: &Value) -> Value {
    let cx = j_i32(args, "x", j_i32(args, "cx", 0));
    let cz = j_i32(args, "z", j_i32(args, "cz", 0));
    let y0 = resolve_y(world, args, "y", cx, cz, 65);

    // Resolve species gracefully: `species` > `tree_type` > `style` > `kind` (if not generic "tree"/"custom_tree")
    let raw_sp = args
        .get("species")
        .or_else(|| args.get("tree_type"))
        .or_else(|| args.get("style"))
        .and_then(|v| v.as_str())
        .unwrap_or_else(|| {
            let k = j_str(args, "kind", "oak");
            if matches!(
                k.to_lowercase().as_str(),
                "tree" | "custom_tree" | "botanical_tree"
            ) {
                "oak"
            } else {
                k
            }
        });
    let species = normalize_tree_species(raw_sp);
    let seed = args
        .get("seed")
        .and_then(|v| v.as_u64())
        .map(|s| s as u32)
        .unwrap_or_else(|| {
            ((cx.wrapping_mul(73856093))
                ^ (cz.wrapping_mul(19349663))
                ^ (y0.wrapping_mul(83492791))) as u32
        });

    let def_h = match species {
        "alpine_spruce" => 15,
        "ginkgo" => 14,
        "bonsai_pine" => 10,
        "willow" => 11,
        "cherry" => 10,
        "maple" => 10,
        "palm" => 11,
        "cypress" => 12,
        "bamboo_grove" => 10,
        "dead_tree" => 10,
        _ => 12,
    };
    let h = j_i32(args, "h", j_i32(args, "height", def_h)).clamp(5, 36);
    let snow_cap = j_bool(args, "snow_cap", false);
    let leaf_litter = j_bool(args, "leaf_litter", true);

    if species == "bamboo_grove" {
        let rad = j_i32(args, "radius", (h / 3).clamp(3, 6));
        return build_bamboo_grove(world, cx, y0, cz, h, rad, seed);
    }

    let pal = build_tree_palette(world, species, args);
    let mut wood_cells: HashSet<(i32, i32, i32)> = HashSet::new();
    let mut wood_blocks = 0usize;
    let mut leaf_blocks = 0usize;
    let mut drip_bounds = [i32::MAX, i32::MIN, i32::MAX, i32::MIN];

    // Lean vector (user can pass explicit `lean_angle` / `lean_x` / `lean_z` or deterministic organic lean)
    let rand_ang = hash2(cx, cz, seed.wrapping_add(11)) * 2.0 * PI;
    let lean_ang = args
        .get("lean_angle")
        .and_then(|v| v.as_f64())
        .map(|deg| (deg as f32).to_radians())
        .unwrap_or(rand_ang);
    let def_lean = match species {
        "bonsai_pine" => 0.42,
        "palm" => 0.48,
        "willow" => 0.28,
        "cherry" | "maple" => 0.22,
        "dead_tree" => 0.30,
        "cypress" | "alpine_spruce" => 0.04,
        _ => 0.14,
    };
    let lean_amt = j_f32(args, "lean", def_lean).clamp(0.0, 0.9);
    let ldx = j_f32(args, "lean_x", lean_ang.cos() * lean_amt * h as f32);
    let ldz = j_f32(args, "lean_z", lean_ang.sin() * lean_amt * h as f32);

    // 1) Scale-proportional Flared Buttress Roots (tight compact flare on small trees, majestic roots on large trees!)
    let base_r = if h >= 16 {
        1.45
    } else if h >= 11 {
        1.05
    } else if h >= 8 {
        0.72
    } else {
        0.55
    };
    ground_onto_terrain(world, cx, y0, cz, pal.wood, 8);
    let root_count: usize = match species {
        "cypress" => 2,
        "birch" | "palm" => {
            if h <= 8 {
                2
            } else {
                3
            }
        }
        "mangrove" => 6,
        _ => {
            if h >= 12 {
                5
            } else if h >= 9 {
                3
            } else {
                2
            }
        }
    };
    for ri in 0..root_count {
        let ang = (ri as f32 / root_count as f32) * 2.0 * PI
            + hash2(cx + ri as i32, cz, seed.wrapping_add(29)) * 0.55;
        let reach = if species == "mangrove" {
            (h as f32 * 0.25 + hash2(ri as i32, cz, seed.wrapping_add(41)) * 1.4).clamp(2.2, 4.4)
        } else if h <= 8 {
            (0.9 + hash2(ri as i32, cz, seed.wrapping_add(41)) * 0.45).min(1.4)
        } else if h <= 13 {
            (base_r + 0.45 + hash2(ri as i32, cz, seed.wrapping_add(41)) * 0.65).min(2.1)
        } else {
            (base_r + 0.8 + hash2(ri as i32, cz, seed.wrapping_add(41)) * 0.9).min(3.1)
        };
        let rx = cx as f32 + ang.cos() * reach;
        let rz = cz as f32 + ang.sin() * reach;
        let start_y = if species == "mangrove" {
            y0 as f32 + (h as f32 * 0.28).clamp(1.8, 3.2)
        } else if h <= 9 {
            y0 as f32 + 0.7
        } else {
            y0 as f32 + 1.15
        };
        let p0 = Vec3::new(cx as f32, start_y, cz as f32);
        let pc = Vec3::new(
            cx as f32 + ang.cos() * reach * 0.50,
            y0 as f32 + 0.4,
            cz as f32 + ang.sin() * reach * 0.50,
        );
        let p1 = Vec3::new(rx, (y0 - 1) as f32, rz);
        wood_blocks += draw_wood_curve(
            world,
            WoodCurve {
                p0,
                pc,
                p1,
                r0: (base_r * 0.50).max(0.45),
                r1: 0.44,
            },
            pal.wood,
            pal.wood,
            &mut wood_cells,
        );
        let irx = rx.round() as i32;
        let irz = rz.round() as i32;
        ground_onto_terrain(world, irx, y0 - 1, irz, pal.wood, 7);
        // Subtle root-collar moss pad & mossy soil integration
        if hash2(irx, irz, seed.wrapping_add(83)) < 0.55 {
            if world.get_id(irx, y0 - 1, irz) != 0 && hash2(irx, irz, seed.wrapping_add(91)) < 0.45
            {
                world.set_id(irx, y0 - 1, irz, pal.moss_block);
            }
            if world.get_id(irx, y0, irz) == 0 {
                world.set_id(irx, y0, irz, pal.moss_carpet);
            }
        }
    }

    // 2) Species-Specific Skeleton Trunk, Boughs, Twigs & Sculpted Canopy Pads!
    match species {
        "bonsai_pine" => {
            // Sinuous S-curved Oriental Ancient Pine (迎客松) with cantilevered horizontal cloud pads!
            let p0 = Vec3::new(cx as f32, y0 as f32, cz as f32);
            let pc = Vec3::new(
                cx as f32 + ldx * 0.15 - ldz * 0.28,
                y0 as f32 + h as f32 * 0.55,
                cz as f32 + ldz * 0.15 + ldx * 0.28,
            );
            let p1 = Vec3::new(
                cx as f32 + ldx,
                y0 as f32 + h as f32 * 0.92,
                cz as f32 + ldz,
            );
            wood_blocks += draw_wood_curve(
                world,
                WoodCurve {
                    p0,
                    pc,
                    p1,
                    r0: base_r.max(0.95),
                    r1: 0.55,
                },
                pal.wood,
                pal.twig,
                &mut wood_cells,
            );

            let pad_tiers = if h >= 12 { 5 } else { 4 };
            for ti in 0..pad_tiers {
                let frac = 0.44 + (ti as f32 / (pad_tiers - 1).max(1) as f32) * 0.54;
                let b_start = Vec3::quad_bezier(p0, pc, p1, frac);
                // Dramatic reaching lower welcoming bough on tier 0, alternating horizontal cloud pads upward!
                let side_ang = lean_ang
                    + match ti {
                        0 => 0.25,
                        1 => -1.55,
                        2 => 1.75,
                        3 => -0.65,
                        _ => 0.1,
                    }
                    + (hash2(ti, cx, seed.wrapping_add(149)) - 0.5) * 0.45;
                let reach = if ti == 0 {
                    (h as f32 * 0.58).clamp(3.8, 8.5)
                } else if ti == pad_tiers - 1 {
                    (h as f32 * 0.22).clamp(1.6, 3.8)
                } else {
                    (h as f32 * (0.48 - frac * 0.18)).clamp(2.8, 6.8)
                };
                let b_end = Vec3::new(
                    b_start.x + side_ang.cos() * reach,
                    b_start.y + if ti == 0 { -0.4 } else { 0.8 + frac * 0.9 },
                    b_start.z + side_ang.sin() * reach,
                );
                let b_ctrl = Vec3::new(
                    lerp(b_start.x, b_end.x, 0.55),
                    b_start.y + 0.9,
                    lerp(b_start.z, b_end.z, 0.55),
                );
                wood_blocks += draw_wood_curve(
                    world,
                    WoodCurve {
                        p0: b_start,
                        pc: b_ctrl,
                        p1: b_end,
                        r0: 0.62,
                        r1: 0.42,
                    },
                    pal.wood,
                    pal.twig,
                    &mut wood_cells,
                );

                // Wide, crisp, flat-bottomed pine needle cloud pad sitting cleanly atop the bough tip!
                let prx = (reach * 0.62).clamp(2.4, 4.8);
                let pry = (prx * 0.42).clamp(1.3, 2.2);
                let prz =
                    (prx * (0.78 + hash2(ti, cz, seed.wrapping_add(211)) * 0.35)).clamp(2.2, 4.6);
                leaf_blocks += place_foliage_pad(
                    world,
                    FoliagePadSpec {
                        center: [b_end.x, b_end.y + 0.9, b_end.z],
                        radii: [prx, pry, prz],
                        porosity: 0.18,
                        flat_underside: true,
                        snow_cap,
                        seed: seed.wrapping_add(ti as u32 * 73),
                    },
                    &pal,
                    &wood_cells,
                    &mut drip_bounds,
                );
                // Secondary offset sub-cloud for natural asymmetric bonsai layering
                if ti < pad_tiers - 1 {
                    let s_ang = side_ang + 0.85;
                    leaf_blocks += place_foliage_pad(
                        world,
                        FoliagePadSpec {
                            center: [
                                b_end.x + s_ang.cos() * (prx * 0.48),
                                b_end.y + 1.3,
                                b_end.z + s_ang.sin() * (prx * 0.48),
                            ],
                            radii: [prx * 0.65, pry * 0.82, prz * 0.65],
                            porosity: 0.22,
                            flat_underside: true,
                            snow_cap,
                            seed: seed.wrapping_add(ti as u32 * 131 + 17),
                        },
                        &pal,
                        &wood_cells,
                        &mut drip_bounds,
                    );
                }
            }
            // Crown summit cloud cap
            leaf_blocks += place_foliage_pad(
                world,
                FoliagePadSpec {
                    center: [p1.x, p1.y + 1.2, p1.z],
                    radii: [
                        (h as f32 * 0.30).clamp(2.4, 4.4),
                        1.6,
                        (h as f32 * 0.28).clamp(2.2, 4.2),
                    ],
                    porosity: 0.18,
                    flat_underside: true,
                    snow_cap,
                    seed: seed.wrapping_add(509),
                },
                &pal,
                &wood_cells,
                &mut drip_bounds,
            );
        }

        "willow" => {
            // Waterfront Weeping Willow (垂柳): leaning curved trunk + arching boughs + cascading leaf curtains!
            let p0 = Vec3::new(cx as f32, y0 as f32, cz as f32);
            let pc = Vec3::new(
                cx as f32 + ldx * 0.45,
                y0 as f32 + h as f32 * 0.52,
                cz as f32 + ldz * 0.45,
            );
            let p1 = Vec3::new(
                cx as f32 + ldx,
                y0 as f32 + h as f32 * 0.78,
                cz as f32 + ldz,
            );
            wood_blocks += draw_wood_curve(
                world,
                WoodCurve {
                    p0,
                    pc,
                    p1,
                    r0: base_r.max(1.0),
                    r1: 0.62,
                },
                pal.wood,
                pal.twig,
                &mut wood_cells,
            );

            let limbs = 7;
            let mut curtain_anchors: Vec<(i32, i32, i32)> = Vec::new();
            for li in 0..limbs {
                let ang = (li as f32 / limbs as f32) * 2.0 * PI
                    + hash2(li, cx, seed.wrapping_add(61)) * 0.45;
                let reach = (h as f32 * (0.42 + hash2(li, cz, seed.wrapping_add(97)) * 0.20))
                    .clamp(3.2, 6.8);
                let b0 = Vec3::quad_bezier(p0, pc, p1, 0.72 + (li % 3) as f32 * 0.11);
                let bc = Vec3::new(
                    b0.x + ang.cos() * reach * 0.55,
                    b0.y + 2.4,
                    b0.z + ang.sin() * reach * 0.55,
                );
                let b1 = Vec3::new(
                    b0.x + ang.cos() * reach,
                    b0.y + 0.6,
                    b0.z + ang.sin() * reach,
                );
                wood_blocks += draw_wood_curve(
                    world,
                    WoodCurve {
                        p0: b0,
                        pc: bc,
                        p1: b1,
                        r0: 0.58,
                        r1: 0.42,
                    },
                    pal.wood,
                    pal.twig,
                    &mut wood_cells,
                );
                leaf_blocks += place_foliage_pad(
                    world,
                    FoliagePadSpec {
                        center: [bc.x, bc.y + 0.4, bc.z],
                        radii: [2.6, 1.8, 2.6],
                        porosity: 0.22,
                        flat_underside: false,
                        snow_cap,
                        seed: seed.wrapping_add(li as u32 * 53),
                    },
                    &pal,
                    &wood_cells,
                    &mut drip_bounds,
                );
                leaf_blocks += place_foliage_pad(
                    world,
                    FoliagePadSpec {
                        center: [b1.x, b1.y + 0.3, b1.z],
                        radii: [2.3, 1.5, 2.3],
                        porosity: 0.20,
                        flat_underside: false,
                        snow_cap,
                        seed: seed.wrapping_add(li as u32 * 89 + 7),
                    },
                    &pal,
                    &wood_cells,
                    &mut drip_bounds,
                );
                // Sample weeping curtain drop points along outer rim of each arch limb
                for k in 0..5 {
                    let ca = ang + (k as f32 - 2.0) * 0.38;
                    let cr = reach * (0.72 + (k % 2) as f32 * 0.28);
                    curtain_anchors.push((
                        (b0.x + ca.cos() * cr).round() as i32,
                        (b1.y + 0.4).round() as i32,
                        (b0.z + ca.sin() * cr).round() as i32,
                    ));
                }
            }
            // Top umbrella dome
            leaf_blocks += place_foliage_pad(
                world,
                FoliagePadSpec {
                    center: [p1.x, p1.y + 2.0, p1.z],
                    radii: [
                        (h as f32 * 0.34).clamp(2.8, 4.6),
                        2.0,
                        (h as f32 * 0.34).clamp(2.8, 4.6),
                    ],
                    porosity: 0.20,
                    flat_underside: false,
                    snow_cap,
                    seed: seed.wrapping_add(701),
                },
                &pal,
                &wood_cells,
                &mut drip_bounds,
            );
            // Cascading weeping willow curtains (ALWAYS anchored directly beneath real canopy foliage — ZERO floating strands!)
            for (idx, (ax, ay, az)) in curtain_anchors.into_iter().enumerate() {
                let mut anchor_top = None;
                for probe in (ay.saturating_sub(1)..=(ay + 4).min(world.max_y_limit)).rev() {
                    if world.get_id(ax, probe, az) != 0 && world.get_id(ax, probe - 1, az) == 0 {
                        anchor_top = Some(probe - 1);
                        break;
                    }
                }
                let Some(start_y) = anchor_top else {
                    continue;
                };
                let drop_len = 3
                    + (hash2(ax + idx as i32, az, seed.wrapping_add(313)) * (h as f32 * 0.45))
                        as i32;
                let drop_len = drop_len.clamp(3, 8);
                for dy in 0..drop_len {
                    let wy = start_y - dy;
                    if wy <= y0 + 1 || wy < world.min_y_limit {
                        break;
                    }
                    // Stop cleanly before colliding with solid ground/roofs/water
                    if world.get_id(ax, wy - 1, az) != 0 && dy >= 2 {
                        break;
                    }
                    if world.get_id(ax, wy, az) == 0 {
                        let blk = if dy % 2 == 0 {
                            pal.hanging_a
                        } else {
                            pal.hanging_b
                        };
                        world.set_id(ax, wy, az, blk);
                        leaf_blocks += 1;
                    }
                }
            }
        }

        "alpine_spruce" => {
            // Tiered Nordic/Alpine Conifer with genuine radial downward-drooping bough whorls!
            let p0 = Vec3::new(cx as f32, y0 as f32, cz as f32);
            let pc = Vec3::new(
                cx as f32 + ldx * 0.5,
                y0 as f32 + h as f32 * 0.5,
                cz as f32 + ldz * 0.5,
            );
            let p1 = Vec3::new(cx as f32 + ldx, y0 as f32 + h as f32, cz as f32 + ldz);
            wood_blocks += draw_wood_curve(
                world,
                WoodCurve {
                    p0,
                    pc,
                    p1,
                    r0: base_r.max(0.85),
                    r1: 0.45,
                },
                pal.wood,
                pal.twig,
                &mut wood_cells,
            );

            let start_dy = (h / 5).clamp(2, 3);
            let mut y = y0 + start_dy;
            let mut tier = 0u32;
            while y < y0 + h - 1 {
                let t = (y - (y0 + start_dy)) as f32 / (h - start_dy).max(1) as f32;
                let max_r = ((1.0 - t * 0.76) * (h as f32 * 0.42).max(3.6)).clamp(1.4, 6.2);
                let arms = if max_r >= 3.2 {
                    6
                } else if max_r >= 2.0 {
                    5
                } else {
                    4
                };
                let rot_off = tier as f32 * 0.67;
                let center = Vec3::quad_bezier(p0, pc, p1, (y - y0) as f32 / h.max(1) as f32);
                let ccx = center.x.round() as i32;
                let ccz = center.z.round() as i32;
                // Lush inner needle collar around trunk at every tier so small/medium spruces never look bare!
                for (dx, dz) in [
                    (1i32, 0i32),
                    (-1, 0),
                    (0, 1),
                    (0, -1),
                    (1, 1),
                    (-1, 1),
                    (1, -1),
                    (-1, -1),
                ] {
                    if (dx.abs() + dz.abs() == 2) && max_r < 2.2 {
                        continue;
                    }
                    for dy2 in 0..=1 {
                        let (nx, ny, nz) = (ccx + dx, y + dy2, ccz + dz);
                        if ny <= world.max_y_limit
                            && !wood_cells.contains(&(nx, ny, nz))
                            && world.get_id(nx, ny, nz) == 0
                        {
                            world.set_id(
                                nx,
                                ny,
                                nz,
                                if dy2 > 0 { pal.leaf_main } else { pal.leaf_alt },
                            );
                            leaf_blocks += 1;
                            drip_bounds[0] = drip_bounds[0].min(nx);
                            drip_bounds[1] = drip_bounds[1].max(nx);
                            drip_bounds[2] = drip_bounds[2].min(nz);
                            drip_bounds[3] = drip_bounds[3].max(nz);
                        }
                    }
                }

                for ai in 0..arms {
                    let ang = rot_off
                        + (ai as f32 / arms as f32) * 2.0 * PI
                        + (hash2(ai, tier as i32, seed.wrapping_add(173)) - 0.5) * 0.32;
                    let arm_len =
                        max_r * (0.78 + hash2(tier as i32, ai, seed.wrapping_add(239)) * 0.34);
                    let steps = arm_len.ceil() as i32;
                    for s in 1..=steps {
                        let f = s as f32 / steps.max(1) as f32;
                        let droop = (f * f * 1.45).round() as i32;
                        let wx = (center.x + ang.cos() * arm_len * f).round() as i32;
                        let wz = (center.z + ang.sin() * arm_len * f).round() as i32;
                        let wy = y - droop;
                        if wy < y0 + 1 || wy > world.max_y_limit {
                            continue;
                        }
                        // Inner timber rib on wide lower tiers
                        if f < 0.45 && max_r >= 3.0 {
                            world.set_id(wx, wy, wz, pal.wood);
                            wood_cells.insert((wx, wy, wz));
                            wood_blocks += 1;
                        }
                        // Needles around each drooping bough arm
                        for (dx, dy2, dz) in [
                            (0, 0, 0),
                            (0, 1, 0),
                            (1, 0, 0),
                            (-1, 0, 0),
                            (0, 0, 1),
                            (0, 0, -1),
                        ] {
                            if f > 0.78
                                && (dx != 0 || dz != 0)
                                && hash3(wx + dx, wy + dy2, wz + dz, seed) < 0.55
                            {
                                continue;
                            }
                            let nx = wx + dx;
                            let ny = wy + dy2;
                            let nz = wz + dz;
                            if !wood_cells.contains(&(nx, ny, nz)) && world.get_id(nx, ny, nz) == 0
                            {
                                let blk = if dy2 > 0 { pal.leaf_main } else { pal.leaf_alt };
                                world.set_id(nx, ny, nz, blk);
                                leaf_blocks += 1;
                                drip_bounds[0] = drip_bounds[0].min(nx);
                                drip_bounds[1] = drip_bounds[1].max(nx);
                                drip_bounds[2] = drip_bounds[2].min(nz);
                                drip_bounds[3] = drip_bounds[3].max(nz);
                                if snow_cap
                                    && dy2 > 0
                                    && world.get_id(nx, ny + 1, nz) == 0
                                    && hash2(nx, nz, seed) < 0.65
                                {
                                    world.set_id(nx, ny + 1, nz, pal.snow);
                                }
                            }
                        }
                    }
                }
                y += 2;
                tier += 1;
            }
            // Crisp tapered Alpine spire tip (cross collar -> needle point!)
            let tip_x = p1.x.round() as i32;
            let tip_z = p1.z.round() as i32;
            let tip_y = p1.y.round() as i32;
            for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1), (0, 0)] {
                if tip_y <= world.max_y_limit && world.get_id(tip_x + dx, tip_y, tip_z + dz) == 0 {
                    world.set_id(tip_x + dx, tip_y, tip_z + dz, pal.leaf_main);
                    leaf_blocks += 1;
                }
            }
            for dy in 1..=2 {
                let ty = (tip_y + dy).min(world.max_y_limit);
                world.set_id(tip_x, ty, tip_z, pal.leaf_main);
                leaf_blocks += 1;
            }
        }

        "palm" => {
            // Sweeping Coastal Palm with 7 parabolic ribbed fronds & coconuts (scaled cleanly to h)!
            let p0 = Vec3::new(cx as f32, y0 as f32, cz as f32);
            let pc = Vec3::new(
                cx as f32 + ldx * 0.25,
                y0 as f32 + h as f32 * 0.62,
                cz as f32 + ldz * 0.25,
            );
            let p1 = Vec3::new(cx as f32 + ldx, y0 as f32 + h as f32, cz as f32 + ldz);
            wood_blocks += draw_wood_curve(
                world,
                WoodCurve {
                    p0,
                    pc,
                    p1,
                    r0: 0.72,
                    r1: 0.48,
                },
                pal.wood,
                pal.wood,
                &mut wood_cells,
            );

            let top_x = p1.x.round() as i32;
            let top_y = p1.y.round() as i32;
            let top_z = p1.z.round() as i32;
            // Crown heart leaves + coconuts tucked cleanly under crown
            if top_y < world.max_y_limit {
                world.set_id(top_x, top_y + 1, top_z, pal.leaf_main);
                leaf_blocks += 1;
            }
            let coco = world.palette.get_or_insert("brown_terracotta");
            for (dx, dz) in [(1, 0), (-1, 0), (0, 1)] {
                if world.get_id(top_x + dx, top_y - 1, top_z + dz) == 0 {
                    world.set_id(top_x + dx, top_y - 1, top_z + dz, coco);
                }
            }
            let fronds = 5;
            for fi in 0..fronds {
                let ang = (fi as f32 / fronds as f32) * 2.0 * PI
                    + hash2(fi, cx, seed.wrapping_add(41)) * 0.30;
                let flen = (h as f32 * 0.55).clamp(3.8, 7.2);
                let steps = (flen * 2.5).ceil() as i32;
                let px_dir = -ang.sin();
                let pz_dir = ang.cos();
                let mut prev_pt: Option<(i32, i32, i32)> = Some((top_x, top_y, top_z));
                for s in 1..=steps {
                    let f = s as f32 / steps as f32;
                    let arc_y = (f * PI * 0.68).sin() * (flen * 0.42).clamp(1.6, 2.6)
                        - f * f * (flen * 0.52).clamp(1.9, 3.2);
                    let fx = p1.x + ang.cos() * flen * f;
                    let fy = p1.y + 0.6 + arc_y;
                    let fz = p1.z + ang.sin() * flen * f;
                    let ix = fx.round() as i32;
                    let iy = fy.round() as i32;
                    let iz = fz.round() as i32;
                    if iy >= world.min_y_limit && iy <= world.max_y_limit {
                        // Keep midrib 6-connected with lush palm foliage (no floating wood slabs!)
                        if let Some((px, py, pz)) = prev_pt {
                            let (mut cx_s, mut cy_s, mut cz_s) = (px, py, pz);
                            while cx_s != ix || cy_s != iy || cz_s != iz {
                                if cx_s != ix {
                                    cx_s += (ix - cx_s).signum();
                                } else if cz_s != iz {
                                    cz_s += (iz - cz_s).signum();
                                } else if cy_s != iy {
                                    cy_s += (iy - cy_s).signum();
                                }
                                if cy_s >= world.min_y_limit
                                    && cy_s <= world.max_y_limit
                                    && world.get_id(cx_s, cy_s, cz_s) == 0
                                {
                                    world.set_id(cx_s, cy_s, cz_s, pal.leaf_main);
                                    leaf_blocks += 1;
                                }
                            }
                        }
                        prev_pt = Some((ix, iy, iz));
                        world.set_id(ix, iy, iz, pal.leaf_main);
                        leaf_blocks += 1;
                        drip_bounds[0] = drip_bounds[0].min(ix);
                        drip_bounds[1] = drip_bounds[1].max(ix);
                        drip_bounds[2] = drip_bounds[2].min(iz);
                        drip_bounds[3] = drip_bounds[3].max(iz);
                        // Frond leaflets on both sides of the midrib
                        if f > 0.16 && f < 0.88 {
                            for side in [-1.0f32, 1.0] {
                                let lx = (fx + px_dir * side).round() as i32;
                                let lz = (fz + pz_dir * side).round() as i32;
                                if world.get_id(lx, iy, lz) == 0 {
                                    world.set_id(lx, iy, lz, pal.leaf_alt);
                                    leaf_blocks += 1;
                                }
                            }
                        }
                    }
                }
            }
        }

        "cypress" => {
            // Mediterranean Sculpted Pencil Cypress (graceful flame-tapered silhouette + slender finial tip!)
            let sway_x = (hash2(cx, cz, seed.wrapping_add(17)) - 0.5) * 0.9;
            let sway_z = (hash2(cz, cx, seed.wrapping_add(31)) - 0.5) * 0.9;
            let p0 = Vec3::new(cx as f32, y0 as f32, cz as f32);
            let pc = Vec3::new(
                cx as f32 + sway_x * 0.6,
                y0 as f32 + (h as f32) * 0.5,
                cz as f32 + sway_z * 0.6,
            );
            let p1 = Vec3::new(
                cx as f32 + sway_x,
                y0 as f32 + (h - 2) as f32,
                cz as f32 + sway_z,
            );
            wood_blocks += draw_wood_curve(
                world,
                WoodCurve {
                    p0,
                    pc,
                    p1,
                    r0: 0.52,
                    r1: 0.45,
                },
                pal.wood,
                pal.wood,
                &mut wood_cells,
            );
            let start_dy = if h <= 8 { 1 } else { 2 };
            for dy in start_dy..=(h + 1) {
                let t = (dy - start_dy) as f32 / (h + 2 - start_dy).max(1) as f32;
                let center = Vec3::quad_bezier(p0, pc, p1, t.clamp(0.0, 1.0));
                let profile = (t * PI).sin().powf(0.52) * (1.28 - 0.50 * t);
                let rad = (profile * (h as f32 * 0.25).clamp(2.0, 3.3)).max(0.50);
                let ri = rad.ceil() as i32;
                let ccx = center.x.round() as i32;
                let ccz = center.z.round() as i32;
                for dx in -ri..=ri {
                    for dz in -ri..=ri {
                        let d = ((dx * dx + dz * dz) as f32).sqrt();
                        let n = noise3(
                            (ccx + dx) as f32 * 0.6,
                            (y0 + dy) as f32 * 0.5,
                            (ccz + dz) as f32 * 0.6,
                            seed,
                        );
                        if d + (n - 0.5) * 0.55 <= rad {
                            let wy = y0 + dy;
                            if !wood_cells.contains(&(ccx + dx, wy, ccz + dz))
                                && world.get_id(ccx + dx, wy, ccz + dz) == 0
                            {
                                let blk = if n > 0.66 {
                                    pal.leaf_alt
                                } else {
                                    pal.leaf_main
                                };
                                world.set_id(ccx + dx, wy, ccz + dz, blk);
                                leaf_blocks += 1;
                                drip_bounds[0] = drip_bounds[0].min(ccx + dx);
                                drip_bounds[1] = drip_bounds[1].max(ccx + dx);
                                drip_bounds[2] = drip_bounds[2].min(ccz + dz);
                                drip_bounds[3] = drip_bounds[3].max(ccz + dz);
                            }
                        }
                    }
                }
            }
            // Slender flame spire top
            let tip_x = p1.x.round() as i32;
            let tip_z = p1.z.round() as i32;
            for dy in 1..=2 {
                let wy = (y0 + h + dy).min(world.max_y_limit);
                if world.get_id(tip_x, wy, tip_z) == 0 {
                    world.set_id(tip_x, wy, tip_z, pal.leaf_main);
                    leaf_blocks += 1;
                }
            }
        }

        "dead_tree" => {
            // Gnarled Weathered Dead Tree with jagged bare antler boughs & twigs
            let p0 = Vec3::new(cx as f32, y0 as f32, cz as f32);
            let pc = Vec3::new(
                cx as f32 + ldx * 0.25,
                y0 as f32 + h as f32 * 0.52,
                cz as f32 + ldz * 0.25,
            );
            let p1 = Vec3::new(
                cx as f32 + ldx,
                y0 as f32 + h as f32 * 0.85,
                cz as f32 + ldz,
            );
            wood_blocks += draw_wood_curve(
                world,
                WoodCurve {
                    p0,
                    pc,
                    p1,
                    r0: base_r.max(0.9),
                    r1: 0.45,
                },
                pal.wood,
                pal.twig,
                &mut wood_cells,
            );
            for bi in 0..5 {
                let frac = 0.48 + bi as f32 * 0.12;
                let b0 = Vec3::quad_bezier(p0, pc, p1, frac.min(0.95));
                let ang = bi as f32 * 1.42 + hash2(bi, cx, seed.wrapping_add(53));
                let reach = (h as f32 * (0.34 + hash2(cz, bi, seed.wrapping_add(77)) * 0.22))
                    .clamp(2.5, 5.5);
                let b1 = Vec3::new(
                    b0.x + ang.cos() * reach,
                    b0.y + 1.8 + (bi % 2) as f32 * 1.4,
                    b0.z + ang.sin() * reach,
                );
                let bc = Vec3::new(lerp(b0.x, b1.x, 0.5), b0.y + 0.4, lerp(b0.z, b1.z, 0.5));
                wood_blocks += draw_wood_curve(
                    world,
                    WoodCurve {
                        p0: b0,
                        pc: bc,
                        p1: b1,
                        r0: 0.58,
                        r1: 0.36,
                    },
                    pal.wood,
                    pal.twig,
                    &mut wood_cells,
                );
            }
        }

        _ => {
            // Spreading Crown Skeleton: Ancient Oak / Cherry / Maple / Ginkgo / Birch / Acacia / Dark Oak / Jungle / Mangrove / Pale Oak / Fantasy
            let is_flat_umbrella = species == "acacia";
            let is_vase = matches!(species, "cherry" | "maple");
            let is_tall_slender = species == "birch";
            let is_solid_autumn = matches!(species, "maple" | "ginkgo");
            let trunk_top_frac = if is_vase {
                0.58
            } else if is_tall_slender {
                0.76
            } else {
                0.64
            };

            let p0 = Vec3::new(cx as f32, y0 as f32, cz as f32);
            let pc = Vec3::new(
                cx as f32 + ldx * 0.35 - ldz * 0.15,
                y0 as f32 + h as f32 * trunk_top_frac * 0.55,
                cz as f32 + ldz * 0.35 + ldx * 0.15,
            );
            let p1 = Vec3::new(
                cx as f32 + ldx,
                y0 as f32 + h as f32 * trunk_top_frac,
                cz as f32 + ldz,
            );
            let trunk_r0 = if is_tall_slender {
                (base_r * 0.72).max(0.58)
            } else {
                base_r
            };
            wood_blocks += draw_wood_curve(
                world,
                WoodCurve {
                    p0,
                    pc,
                    p1,
                    r0: trunk_r0,
                    r1: 0.58,
                },
                pal.wood,
                pal.twig,
                &mut wood_cells,
            );

            let bough_count = match species {
                "birch" => 5,
                "acacia" => 4,
                "cherry" | "maple" | "ginkgo" => 6,
                _ => {
                    if h >= 13 {
                        6
                    } else {
                        5
                    }
                }
            };
            for bi in 0..bough_count {
                let ang = (bi as f32 / bough_count as f32) * 2.0 * PI
                    + hash2(bi, cx, seed.wrapping_add(109)) * 0.55;
                let frac = (0.62 + (bi % 3) as f32 * 0.16).min(0.98);
                let b0 = Vec3::quad_bezier(p0, pc, p1, frac);
                let spread = if is_flat_umbrella {
                    h as f32 * 0.48
                } else if is_vase {
                    h as f32 * 0.46
                } else if is_tall_slender {
                    h as f32 * 0.28
                } else {
                    h as f32 * 0.38
                };
                let reach = (spread * (0.78 + hash2(bi, cz, seed.wrapping_add(163)) * 0.42))
                    .clamp(2.2, 7.2);
                let lift = if is_flat_umbrella {
                    h as f32 * 0.30
                } else if is_tall_slender {
                    h as f32 * 0.26
                } else {
                    h as f32 * (0.24 + (bi % 2) as f32 * 0.12)
                };
                let b1 = Vec3::new(
                    b0.x + ang.cos() * reach,
                    b0.y + lift,
                    b0.z + ang.sin() * reach,
                );
                let bc = Vec3::new(
                    lerp(b0.x, b1.x, 0.52),
                    lerp(b0.y, b1.y, if is_vase { 0.35 } else { 0.62 }),
                    lerp(b0.z, b1.z, 0.52),
                );
                wood_blocks += draw_wood_curve(
                    world,
                    WoodCurve {
                        p0: b0,
                        pc: bc,
                        p1: b1,
                        r0: 0.62,
                        r1: 0.40,
                    },
                    pal.wood,
                    pal.twig,
                    &mut wood_cells,
                );

                // Sculpted airy foliage pad perched over each primary bough tip!
                let prx = if is_flat_umbrella {
                    (reach * 0.72).clamp(2.8, 4.8)
                } else {
                    (reach * 0.62).clamp(2.2, 4.4)
                };
                let pry = if is_flat_umbrella {
                    1.15
                } else if is_solid_autumn {
                    (prx * 0.42).clamp(1.2, 2.0)
                } else if is_vase {
                    (prx * 0.54).clamp(1.5, 2.5)
                } else {
                    (prx * 0.64).clamp(1.6, 2.8)
                };
                let prz = (prx * (0.82 + hash2(bi, cx ^ cz, seed.wrapping_add(277)) * 0.32))
                    .clamp(2.0, 4.4);
                let porosity = if is_solid_autumn {
                    0.42
                } else if matches!(species, "cherry" | "birch") {
                    0.28
                } else {
                    0.18
                };
                leaf_blocks += place_foliage_pad(
                    world,
                    FoliagePadSpec {
                        center: [b1.x, b1.y + if is_flat_umbrella { 0.5 } else { 0.9 }, b1.z],
                        radii: [prx, pry, prz],
                        porosity,
                        flat_underside: is_flat_umbrella || is_vase,
                        snow_cap,
                        seed: seed.wrapping_add(bi as u32 * 97 + 13),
                    },
                    &pal,
                    &wood_cells,
                    &mut drip_bounds,
                );

                // Secondary sub-twig & smaller offset cloud for rich silhouette break-up
                if reach >= 3.2 {
                    let s_ang = ang + if bi % 2 == 0 { 0.68 } else { -0.68 };
                    let sb0 = Vec3::quad_bezier(b0, bc, b1, 0.58);
                    let sb1 = Vec3::new(
                        sb0.x + s_ang.cos() * (reach * 0.48),
                        sb0.y + 1.3,
                        sb0.z + s_ang.sin() * (reach * 0.48),
                    );
                    wood_blocks += draw_wood_curve(
                        world,
                        WoodCurve {
                            p0: sb0,
                            pc: sb0,
                            p1: sb1,
                            r0: 0.45,
                            r1: 0.38,
                        },
                        pal.wood,
                        pal.twig,
                        &mut wood_cells,
                    );
                    leaf_blocks += place_foliage_pad(
                        world,
                        FoliagePadSpec {
                            center: [sb1.x, sb1.y + 0.7, sb1.z],
                            radii: [prx * 0.68, pry * 0.78, prz * 0.68],
                            porosity: porosity + 0.04,
                            flat_underside: is_flat_umbrella,
                            snow_cap,
                            seed: seed.wrapping_add(bi as u32 * 151 + 41),
                        },
                        &pal,
                        &wood_cells,
                        &mut drip_bounds,
                    );
                }

                // Hanging accents for pale_oak / fantasy / jungle / mangrove
                if matches!(species, "pale_oak" | "fantasy" | "jungle" | "mangrove")
                    && pal.hanging_a != 0
                {
                    for k in 0..3 {
                        let ha = ang + (k as f32 - 1.0) * 0.6;
                        let hx = (b1.x + ha.cos() * (prx * 0.65)).round() as i32;
                        let hz = (b1.z + ha.sin() * (prx * 0.65)).round() as i32;
                        let start_hy = (b1.y - 0.5).round() as i32;
                        let hlen = 2 + (hash2(hx, hz, seed.wrapping_add(613)) * 3.0) as i32;
                        for dy in 0..hlen {
                            let wy = start_hy - dy;
                            if wy <= y0 + 2 || world.get_id(hx, wy, hz) != 0 {
                                break;
                            }
                            if world.get_id(hx, wy + 1, hz) != 0 {
                                world.set_id(hx, wy, hz, pal.hanging_a);
                                leaf_blocks += 1;
                            }
                        }
                    }
                }
            }

            // Crown summit dome so center canopy feels cohesive yet naturally layered
            if !is_flat_umbrella {
                let top_r = (h as f32 * if is_tall_slender { 0.24 } else { 0.30 }).clamp(2.2, 4.4);
                leaf_blocks += place_foliage_pad(
                    world,
                    FoliagePadSpec {
                        center: [p1.x, p1.y + h as f32 * 0.28, p1.z],
                        radii: [top_r, (top_r * 0.62).clamp(1.6, 2.8), top_r],
                        porosity: 0.20,
                        flat_underside: is_vase,
                        snow_cap,
                        seed: seed.wrapping_add(887),
                    },
                    &pal,
                    &wood_cells,
                    &mut drip_bounds,
                );
            }
        }
    }

    // 3) Ground Petal / Fallen-Leaf / Moss Scatter under Canopy Drip Line
    let litter_density = match species {
        "cherry" | "maple" | "ginkgo" => 0.42,
        "dead_tree" => 0.0,
        _ => 0.20,
    };
    let litter_blocks = if leaf_litter && litter_density > 0.0 {
        scatter_ground_litter(world, [cx, y0, cz], drip_bounds, litter_density, &pal, seed)
    } else {
        0
    };

    json!({
        "kind": "custom_tree",
        "species": species,
        "origin": [cx, y0, cz],
        "height": h,
        "seed": seed,
        "wood_blocks": wood_blocks,
        "leaf_blocks": leaf_blocks,
        "litter_blocks": litter_blocks,
        "all_leaves_persistent": true
    })
}

// ============================================================================
// Organic Landscape & Garden Solvers (Taihu Rockery / Waterfall / Path / Bridge)
// ============================================================================

/// Sculptural Garden Rockery Solver (`kind="garden_rock" | "taihu_rock" | "rockery" | "boulder"`).
/// Styles: `taihu` (瘦皱漏透 with carved erosion holes!), `layered_cliff`, `mossy_boulder`, `zen_rock`.
pub fn build_garden_rock_with_report(world: &mut World, args: &Value) -> Value {
    let cx = j_i32(args, "x", j_i32(args, "cx", 0));
    let cz = j_i32(args, "z", j_i32(args, "cz", 0));
    let y0 = resolve_y(world, args, "y", cx, cz, 65) - 1; // Embed rock firmly into ground!
    let raw_style = j_str(args, "style", j_str(args, "rock_style", "taihu")).to_lowercase();
    let style =
        if raw_style.contains("cliff") || raw_style.contains("layer") || raw_style.contains("层岩")
        {
            "layered_cliff"
        } else if raw_style.contains("zen") || raw_style.contains("枯山水") {
            "zen_rock"
        } else if raw_style.contains("boulder") || raw_style.contains("巨石") {
            "mossy_boulder"
        } else {
            "taihu"
        };
    let h = j_i32(
        args,
        "h",
        j_i32(args, "height", if style == "taihu" { 9 } else { 6 }),
    )
    .clamp(3, 24);
    let rx = j_f32(
        args,
        "rx",
        j_f32(args, "radius", (h as f32 * 0.55).clamp(2.5, 9.0)),
    )
    .clamp(2.0, 14.0);
    let rz = j_f32(args, "rz", rx * 0.82).clamp(2.0, 14.0);
    let seed = args
        .get("seed")
        .and_then(|v| v.as_u64())
        .map(|s| s as u32)
        .unwrap_or_else(|| {
            ((cx.wrapping_mul(19349663)) ^ (cz.wrapping_mul(83492791)) ^ 0x51a7) as u32
        });
    let mossy = j_bool(args, "mossy", style != "zen_rock");
    let mini_pine = j_bool(args, "mini_pine", false);

    let stone = world.palette.get_or_insert(j_str(args, "stone", "stone"));
    let andesite = world.palette.get_or_insert("andesite");
    let cobble = world.palette.get_or_insert("cobblestone");
    let mossy_cob = world.palette.get_or_insert("mossy_cobblestone");
    let tuff = world.palette.get_or_insert("tuff");
    let deepslate = world.palette.get_or_insert("deepslate");
    let and_slab = world.palette.get_or_insert("andesite_slab[type=bottom]");
    let and_wall = world.palette.get_or_insert("andesite_wall");
    let moss_blk = world.palette.get_or_insert("moss_block");
    let moss_carp = world.palette.get_or_insert("moss_carpet");
    let fern = world.palette.get_or_insert("fern");
    let gravel = world.palette.get_or_insert("gravel");
    let zen_sand = world.palette.get_or_insert("light_gray_concrete_powder");

    let mut solid_cells: HashSet<(i32, i32, i32)> = HashSet::new();
    let mut placed = 0usize;
    let mut carved_holes = 0usize;

    // Optional raked Zen dry-garden gravel ring (`枯山水`)
    if style == "zen_rock" {
        let zen_r = (rx.max(rz) + 4.0).round() as i32;
        for dx in -zen_r..=zen_r {
            for dz in -zen_r..=zen_r {
                let d = ((dx * dx + dz * dz) as f32).sqrt();
                if d <= zen_r as f32 {
                    let ring = (d.round() as i32) % 2 == 0;
                    world.set_id(cx + dx, y0, cz + dz, if ring { gravel } else { zen_sand });
                    placed += 1;
                }
            }
        }
    }

    let i_rx = rx.ceil() as i32 + 1;
    let i_rz = rz.ceil() as i32 + 1;

    // Sculpt main rock mass according to geological archetype
    let hole_y = y0 + (h as f32 * 0.45).round() as i32;
    let hole_r = (rx.min(rz) * 0.36).clamp(1.1, 2.4);

    for dy in 0..=h {
        let wy = y0 + dy;
        if wy < world.min_y_limit || wy > world.max_y_limit {
            continue;
        }
        let t = dy as f32 / h.max(1) as f32;
        for dx in -i_rx..=i_rx {
            for dz in -i_rz..=i_rz {
                let wx = cx + dx;
                let wz = cz + dz;
                let n = fbm3(wx as f32 * 0.24, wy as f32 * 0.26, wz as f32 * 0.24, seed);

                let inside = match style {
                    "taihu" => {
                        // Iconic Taihu "瘦皱漏透": narrow base waist -> dramatic flaring sculpted upper crest!
                        let waist =
                            0.72 + 0.46 * ((t * PI * 1.15 - 0.35).sin()).max(0.0) - t * t * 0.32;
                        let lean_x = (t * 1.6 - 0.5) * rx * 0.24;
                        let nx = (dx as f32 - lean_x) / (rx * waist).max(0.9);
                        let nz = dz as f32 / (rz * waist).max(0.9);
                        let d = (nx * nx + nz * nz).sqrt() + (n - 0.5) * 0.72;
                        // Carve authentic wind-eroded see-through Taihu cavity (`漏/透`)!
                        let hole_d = (((dx as f32 - lean_x * 0.6).powi(2)
                            + (wy - hole_y).pow(2) as f32)
                            .sqrt())
                            / hole_r;
                        if hole_d < 0.88 && t > 0.22 && t < 0.78 && h >= 6 {
                            carved_holes += 1;
                            false
                        } else {
                            d <= 0.96
                        }
                    }
                    "layered_cliff" => {
                        // Sedimentary horizontal strata shelves with natural stepped overhangs
                        let strata = ((dy % 3) as f32 * 0.14) + 0.18 * (dy as f32 * 1.3).sin();
                        let taper = (1.12 - t * 0.78 + strata).max(0.22);
                        let nx = dx as f32 / (rx * taper).max(0.9);
                        let nz = dz as f32 / (rz * taper).max(0.9);
                        (nx * nx + nz * nz).sqrt() + (n - 0.5) * 0.52 <= 1.0
                    }
                    _ => {
                        // Mossy boulder or Zen stone triad
                        let nx = dx as f32 / rx;
                        let ny = (dy as f32) / (h as f32).max(1.0);
                        let nz = dz as f32 / rz;
                        (nx * nx + ny * ny * 1.05 + nz * nz).sqrt() + (n - 0.5) * 0.48 <= 1.0
                    }
                };

                if inside {
                    // Weathering gradient: dark deepslate/tuff base -> andesite/stone body -> mossy pockets
                    let blk = if dy <= 1 && n < 0.55 {
                        deepslate
                    } else if mossy && n > 0.64 && t < 0.72 {
                        mossy_cob
                    } else if n < 0.32 {
                        tuff
                    } else if n < 0.56 {
                        andesite
                    } else if n < 0.78 {
                        stone
                    } else {
                        cobble
                    };
                    world.set_id(wx, wy, wz, blk);
                    solid_cells.insert((wx, wy, wz));
                    placed += 1;
                }
            }
        }
    }

    // Ground every bottom rock cell firmly onto slope so boulders never hover on hillsides!
    let base_cells: Vec<(i32, i32)> = solid_cells
        .iter()
        .filter(|&&(_, wy, _)| wy == y0)
        .map(|&(wx, _, wz)| (wx, wz))
        .collect();
    for (wx, wz) in base_cells {
        ground_onto_terrain(world, wx, y0, wz, tuff, 6);
    }

    // Sculpted silhouette chisel pass: top ledges get organic slabs/moss/ferns, narrow spires get walls!
    let mut top_y_by_col: std::collections::HashMap<(i32, i32), i32> =
        std::collections::HashMap::new();
    for &(wx, wy, wz) in &solid_cells {
        let e = top_y_by_col.entry((wx, wz)).or_insert(wy);
        if wy > *e {
            *e = wy;
        }
    }
    let mut peak_pt = (cx, y0 + 2, cz);
    for (&(wx, wz), &ty) in &top_y_by_col {
        if ty > peak_pt.1 {
            peak_pt = (wx, ty, wz);
        }
        if ty + 1 > world.max_y_limit || world.get_id(wx, ty + 1, wz) != 0 {
            continue;
        }
        let h2 = hash2(wx, wz, seed.wrapping_add(419));
        if mossy && h2 < 0.28 {
            world.set_id(wx, ty, wz, moss_blk);
            world.set_id(wx, ty + 1, wz, if h2 < 0.12 { fern } else { moss_carp });
            placed += 1;
        } else if h2 > 0.74 {
            world.set_id(
                wx,
                ty + 1,
                wz,
                if style == "taihu" && h2 > 0.90 {
                    and_wall
                } else {
                    and_slab
                },
            );
            placed += 1;
        }
    }

    // Optional clinging miniature bonsai pine perched on the rockery peak!
    if mini_pine && h >= 5 {
        let _ = build_custom_tree_with_report(
            world,
            &json!({
                "x": peak_pt.0,
                "y": peak_pt.1 + 1,
                "z": peak_pt.2,
                "species": "bonsai_pine",
                "h": 6,
                "lean": 0.52,
                "leaf_litter": false,
                "seed": seed.wrapping_add(907)
            }),
        );
    }

    json!({
        "kind": "garden_rock",
        "style": style,
        "origin": [cx, y0, cz],
        "height": h,
        "blocks_placed": placed,
        "taihu_cavities_carved": carved_holes,
        "peak": [peak_pt.0, peak_pt.1, peak_pt.2]
    })
}

/// Multi-Tier Cascade Waterfall + Sculpted Cliff + Natural Plunge Pool & Shoreline Ecology (`kind="waterfall"`).
/// 100% backwards-compatible with legacy `(x, z, y_top, y_bot, width, facing)` params!
pub fn build_waterfall_with_report(world: &mut World, args: &Value) -> Value {
    let x = j_i32(args, "x", j_i32(args, "cx", 0));
    let z = j_i32(args, "z", j_i32(args, "cz", 0));
    let y_bot = j_i32(args, "y_bot", j_i32(args, "bottom_y", 64));
    let y_top = j_i32(args, "y_top", j_i32(args, "top_y", y_bot + 12)).max(y_bot + 3);
    let width = j_i32(args, "width", 4).clamp(2, 16);
    let facing = j_str(args, "facing", "south").to_lowercase();
    let drop_h = y_top - y_bot;
    let tiers = j_i32(
        args,
        "tiers",
        if drop_h >= 14 {
            3
        } else if drop_h >= 8 {
            2
        } else {
            1
        },
    )
    .clamp(1, 4);
    let build_cliff = j_bool(args, "build_cliff", true);
    let pool_r = j_i32(args, "pool_radius", (width + 3).clamp(4, 12));
    let seed = args
        .get("seed")
        .and_then(|v| v.as_u64())
        .map(|s| s as u32)
        .unwrap_or_else(|| ((x.wrapping_mul(31337)) ^ (z.wrapping_mul(7919)) ^ y_top) as u32);

    let (ddx, ddz) = match facing.as_str() {
        "north" => (0, -1),
        "east" => (1, 0),
        "west" => (-1, 0),
        _ => (0, 1),
    };
    let (px, pz) = (-ddz, ddx);

    let water = world.palette.get_or_insert("water");
    let foam_glass = world.palette.get_or_insert("white_stained_glass");
    let foam_pane = world.palette.get_or_insert("white_stained_glass_pane");
    let calcite = world.palette.get_or_insert("calcite");
    let stone = world.palette.get_or_insert("stone");
    let andesite = world.palette.get_or_insert("andesite");
    let mossy_cob = world.palette.get_or_insert("mossy_cobblestone");
    let deepslate = world.palette.get_or_insert("deepslate");
    let gravel = world.palette.get_or_insert("gravel");
    let clay = world.palette.get_or_insert("clay");
    let moss_blk = world.palette.get_or_insert("moss_block");
    let moss_carp = world.palette.get_or_insert("moss_carpet");
    let lily = world.palette.get_or_insert("lily_pad");
    let reed = world.palette.get_or_insert("sugar_cane");
    let fern = world.palette.get_or_insert("fern");
    let azalea = world
        .palette
        .get_or_insert("azalea_leaves[persistent=true]");
    let lantern_sub = world.palette.get_or_insert("sea_lantern");

    let hw = width / 2;
    let mut blocks = 0usize;

    // 1) Multi-tier cascade trajectory & organic irregular flanking crag cliff (never a flat rectangular slab!)
    let mut tier_end_out = 1i32;
    let cliff_top_extra = if build_cliff { 4 } else { 0 };
    for y in (y_bot..=(y_top + cliff_top_extra)).rev() {
        let t = ((y_top - y).max(0) as f32 / drop_h.max(1) as f32).clamp(0.0, 1.0);
        // Stepped cascade ledges: water steps outward smoothly across `tiers` rocky shelves
        let tier_step = (t * tiers as f32).floor() as i32;
        let out = 1 + tier_step * 2 + (t * 2.4).round() as i32;
        if y <= y_top {
            tier_end_out = tier_end_out.max(out);
        }

        // Organic tapering natural mountain crag framing the water notch
        if build_cliff {
            let max_flank = hw + 5 + ((t * 3.2) as i32);
            for k in -max_flank..=max_flank {
                let lat = k.abs() as f32 / max_flank.max(1) as f32;
                let n = fbm3(
                    (x + px * k) as f32 * 0.22,
                    y as f32 * 0.24,
                    (z + pz * k) as f32 * 0.22,
                    seed,
                );
                let is_channel = k.abs() <= hw;
                // Natural saddle notch for water channel + rugged flanking crag peaks tapering smoothly to ground!
                let col_crest = if is_channel {
                    y_top
                } else {
                    let peak_bump = ((1.0 - ((lat - 0.42).abs() * 2.2).min(1.0)) * 4.5)
                        - lat * lat * (drop_h as f32 * 0.65);
                    y_top + (peak_bump + (n - 0.45) * 4.5).round() as i32
                };
                if y > col_crest {
                    continue;
                }
                let back_depth = ((1.0 - lat * 0.55) * (3.2 + t * 3.0 + n * 2.2))
                    .round()
                    .max(1.0) as i32;
                let front_out = if is_channel {
                    out - 1
                } else {
                    out + ((0.55 - lat) * 2.2 + (n - 0.42) * 2.4).round() as i32
                };
                for d_out in (front_out - back_depth)..=front_out {
                    let wx = x + ddx * d_out + px * k;
                    let wz = z + ddz * d_out + pz * k;
                    if y < world.min_y_limit || y > world.max_y_limit {
                        continue;
                    }
                    let is_cap = y == col_crest && !is_channel;
                    let blk = if is_cap && n > 0.48 {
                        moss_blk
                    } else if d_out == front_out && is_channel && n > 0.58 {
                        mossy_cob
                    } else if y <= y_bot + 2 {
                        deepslate
                    } else if n < 0.35 {
                        andesite
                    } else if n < 0.70 {
                        stone
                    } else {
                        mossy_cob
                    };
                    world.set_id(wx, y, wz, blk);
                    blocks += 1;
                    // Add lush cliff-shoulder shrubs & ferns on top ledges
                    if is_cap && y < world.max_y_limit && world.get_id(wx, y + 1, wz) == 0 {
                        let hc = hash2(wx, wz, seed.wrapping_add(811));
                        if hc < 0.24 {
                            world.set_id(wx, y + 1, wz, moss_carp);
                        } else if hc < 0.36 {
                            world.set_id(wx, y + 1, wz, fern);
                        } else if hc > 0.90 {
                            world.set_id(wx, y + 1, wz, azalea);
                        }
                    }
                }
            }
        }
        if y > y_top {
            continue;
        }

        // Flowing water ribbon (organic width variation + rocky catch ledge at tier joints)
        let is_tier_lip =
            tiers > 1 && ((y_top - y) % (drop_h / tiers).max(2) == 0) && y > y_bot && y < y_top;
        for k in -hw..=hw {
            let wx = x + ddx * out + px * k;
            let wz = z + ddz * out + pz * k;
            if y >= world.min_y_limit && y <= world.max_y_limit {
                world.set_id(wx, y, wz, water);
                blocks += 1;
                if is_tier_lip {
                    // Wet foam/mist accent at intermediate cascade catch pool
                    let fx = wx + ddx;
                    let fz = wz + ddz;
                    if world.get_id(fx, y, fz) == 0
                        && hash2(fx, fz, seed.wrapping_add(y as u32)) < 0.55
                    {
                        world.set_id(fx, y, fz, if k.abs() == hw { calcite } else { foam_pane });
                        blocks += 1;
                    }
                }
            }
        }
    }

    // 2) Natural Recessed Pebble-Lined Plunge Pool + Shoreline Ecology!
    let pcx = x + ddx * (tier_end_out + pool_r / 2);
    let pcz = z + ddz * (tier_end_out + pool_r / 2);
    let rim_r = pool_r as f32 + 2.2;
    let ir = rim_r.ceil() as i32;

    for dx in -ir..=ir {
        for dz in -ir..=ir {
            let wx = pcx + dx;
            let wz = pcz + dz;
            let n = noise3(
                wx as f32 * 0.25,
                y_bot as f32 * 0.25,
                wz as f32 * 0.25,
                seed.wrapping_add(311),
            );
            let d = ((dx * dx + dz * dz) as f32).sqrt() + (n - 0.5) * 2.2;
            if d <= pool_r as f32 {
                let depth = if d < pool_r as f32 * 0.55 { 3 } else { 2 };
                // Natural gravel/clay/mossy riverbed + subtle sunken lantern shimmer at plunge center
                let bed_y = (y_bot - depth).max(world.min_y_limit);
                let bed_blk = if d < 1.5 {
                    lantern_sub
                } else if n < 0.35 {
                    gravel
                } else if n < 0.65 {
                    clay
                } else {
                    mossy_cob
                };
                world.set_id(wx, bed_y, wz, bed_blk);
                for wy in (bed_y + 1)..=y_bot {
                    world.set_id(wx, wy, wz, water);
                    blocks += 1;
                }
                // Clear air pocket above pool so cliff overhang doesn't bury pool surface
                if wx != x && wz != z {
                    for ay in (y_bot + 1)..=(y_bot + 2) {
                        if ay <= world.max_y_limit && world.get_id(wx, ay, wz) != water {
                            let bn = world
                                .palette
                                .vis(world.get_id(wx, ay, wz))
                                .base_name
                                .as_str();
                            if matches!(bn, "grass_block" | "dirt" | "sand") {
                                world.set_id(wx, ay, wz, 0);
                            }
                        }
                    }
                }
                // Foamy white splash near impact zone, serene lily pads near outer calm water!
                let impact_d = (((wx - (x + ddx * tier_end_out)).pow(2)
                    + (wz - (z + ddz * tier_end_out)).pow(2))
                    as f32)
                    .sqrt();
                let h2 = hash2(wx, wz, seed.wrapping_add(521));
                if impact_d <= width as f32 * 0.95
                    && h2 < 0.42
                    && world.get_id(wx, y_bot + 1, wz) == 0
                {
                    world.set_id(
                        wx,
                        y_bot + 1,
                        wz,
                        if h2 < 0.22 { foam_glass } else { foam_pane },
                    );
                    blocks += 1;
                } else if d > pool_r as f32 * 0.58
                    && d < pool_r as f32 - 0.6
                    && h2 < 0.16
                    && world.get_id(wx, y_bot + 1, wz) == 0
                {
                    world.set_id(wx, y_bot + 1, wz, lily);
                    blocks += 1;
                }
            } else if d <= rim_r {
                // Organic mossy bank stones, reeds & lush shoreline shrubs
                let h2 = hash2(wx, wz, seed.wrapping_add(647));
                if world.get_id(wx, y_bot, wz) == 0 || world.get_id(wx, y_bot, wz) == water {
                    world.set_id(wx, y_bot, wz, if h2 < 0.45 { moss_blk } else { mossy_cob });
                    world.ground_down(wx, y_bot, wz, stone, 4);
                    blocks += 1;
                }
                if world.get_id(wx, y_bot + 1, wz) == 0 {
                    if h2 < 0.16 {
                        for ry in 1..=(2 + (h2 * 10.0) as i32 % 2) {
                            world.set_id(wx, y_bot + ry, wz, reed);
                        }
                        blocks += 2;
                    } else if h2 < 0.34 {
                        world.set_id(wx, y_bot + 1, wz, fern);
                        blocks += 1;
                    } else if h2 < 0.50 {
                        world.set_id(wx, y_bot + 1, wz, moss_carp);
                        blocks += 1;
                    } else if h2 > 0.88 {
                        world.set_id(wx, y_bot + 1, wz, azalea);
                        blocks += 1;
                    }
                }
            }
        }
    }

    json!({
        "kind": "waterfall",
        "crest": [x, y_top, z],
        "plunge_pool_center": [pcx, y_bot, pcz],
        "facing": facing,
        "tiers": tiers,
        "pool_radius": pool_r,
        "blocks_placed": blocks
    })
}

/// Natural Weathered Garden Path / Stepping Stones / Waterfront Boardwalk (`kind="garden_path"`).
pub fn build_garden_path_with_report(world: &mut World, args: &Value) -> Value {
    let raw_style = j_str(args, "style", "flagstone").to_lowercase();
    let style = if raw_style.contains("step") || raw_style.contains("汀步") {
        "stepping_stones"
    } else if raw_style.contains("board")
        || raw_style.contains("wood")
        || raw_style.contains("栈道")
    {
        "wooden_boardwalk"
    } else if raw_style.contains("cobble") || raw_style.contains("鹅卵石") {
        "cobble"
    } else if raw_style.contains("gravel") || raw_style.contains("砂") {
        "gravel"
    } else {
        "flagstone"
    };
    let width = j_f32(
        args,
        "width",
        if style == "stepping_stones" { 1.6 } else { 2.6 },
    )
    .clamp(1.2, 6.0);
    let lanterns = j_bool(args, "lanterns", true);
    let seed = args
        .get("seed")
        .and_then(|v| v.as_u64())
        .map(|s| s as u32)
        .unwrap_or(2026);

    let default_hint_y: Option<f32> = args.get("y").and_then(|v| v.as_f64()).map(|v| v as f32);

    // Collect polyline waypoints from `points: [[x,z], ...]` or `[[x,y,z], ...]` OR auto S-curve from (x0,z0)->(x1,z1)
    let mut pts: Vec<(f32, Option<f32>, f32)> = Vec::new();
    if let Some(arr) = args.get("points").and_then(|v| v.as_array()) {
        for p in arr {
            if let Some(a) = p.as_array() {
                if a.len() >= 3 {
                    let px = a[0].as_f64().unwrap_or(0.0) as f32;
                    let py = a[1].as_f64().map(|v| v as f32);
                    let pz = a[2].as_f64().unwrap_or(0.0) as f32;
                    pts.push((px, py, pz));
                } else if a.len() == 2 {
                    let px = a[0].as_f64().unwrap_or(0.0) as f32;
                    let pz = a[1].as_f64().unwrap_or(0.0) as f32;
                    pts.push((px, default_hint_y, pz));
                }
            }
        }
    }
    if pts.len() < 2 {
        let x0 = j_f32(args, "x0", -12.0);
        let z0 = j_f32(args, "z0", 0.0);
        let x1 = j_f32(args, "x1", 12.0);
        let z1 = j_f32(args, "z1", 0.0);
        let meander = j_f32(args, "meander", 2.5);
        let dx = x1 - x0;
        let dz = z1 - z0;
        let len = (dx * dx + dz * dz).sqrt().max(1.0);
        let nx = -dz / len;
        let nz = dx / len;
        let segs = (len / 2.0).ceil().clamp(4.0, 48.0) as usize;
        for i in 0..=segs {
            let t = i as f32 / segs as f32;
            let sway = (t * PI * 2.0).sin() * meander * (t * PI).sin();
            pts.push((
                x0 + dx * t + nx * sway,
                default_hint_y,
                z0 + dz * t + nz * sway,
            ));
        }
    }

    // Strict terrain-only surface detector: paths NEVER overwrite roofs, eaves, plinths, or building walls!
    let is_paveable_terrain = |world: &World, id: u16| -> bool {
        if id == 0 {
            return false;
        }
        let bn = world.palette.vis(id).base_name.as_str();
        matches!(
            bn,
            "grass_block"
                | "dirt"
                | "coarse_dirt"
                | "podzol"
                | "rooted_dirt"
                | "moss_block"
                | "mud"
                | "packed_mud"
                | "clay"
                | "mycelium"
                | "sand"
                | "red_sand"
                | "gravel"
                | "stone"
                | "deepslate"
                | "tuff"
                | "andesite"
                | "diorite"
                | "granite"
                | "cobblestone"
                | "mossy_cobblestone"
                | "snow_block"
                | "dirt_path"
                | "water"
        )
    };
    let find_path_ground_y =
        |world: &World, wx: i32, wz: i32, hint_y: Option<f32>| -> Option<i32> {
            let (y_hi, y_lo) = if let Some(hy) = hint_y {
                let yi = hy.round() as i32;
                (
                    (yi + 4).min(world.max_y_limit),
                    (yi - 4).max(world.min_y_limit),
                )
            } else {
                let top = world.surface_y(wx, wz, None).min(world.max_y_limit);
                (top, (top - 24).max(world.min_y_limit))
            };
            for wy in (y_lo..=y_hi).rev() {
                let id = world.get_id(wx, wy, wz);
                if !is_paveable_terrain(world, id) {
                    continue;
                }
                // Must have walkable air/foliage directly above (so we never burrow through solid plinth/wall cores)
                if wy < world.max_y_limit {
                    let above = world.get_id(wx, wy + 1, wz);
                    if above != 0 {
                        let abn = world.palette.vis(above).base_name.as_str();
                        let passable = matches!(
                            abn,
                            "short_grass"
                                | "tall_grass"
                                | "fern"
                                | "large_fern"
                                | "dandelion"
                                | "poppy"
                                | "pink_petals"
                                | "moss_carpet"
                                | "snow"
                                | "water"
                        );
                        if !passable {
                            continue;
                        }
                    }
                }
                return Some(wy);
            }
            None
        };

    let sb = world.palette.get_or_insert("stone_bricks");
    let csb = world.palette.get_or_insert("cracked_stone_bricks");
    let msb = world.palette.get_or_insert("mossy_stone_bricks");
    let andesite = world.palette.get_or_insert("andesite");
    let cobble = world.palette.get_or_insert("cobblestone");
    let mcob = world.palette.get_or_insert("mossy_cobblestone");
    let gravel = world.palette.get_or_insert("gravel");
    let coarse = world.palette.get_or_insert("coarse_dirt");
    let stone_slab = world.palette.get_or_insert("stone_brick_slab[type=bottom]");
    let planks = world.palette.get_or_insert("spruce_planks");
    let slab_w = world.palette.get_or_insert("spruce_slab[type=top]");
    let post = world.palette.get_or_insert("spruce_fence");
    let log = world.palette.get_or_insert("stripped_spruce_log[axis=y]");
    let wall_lan = world.palette.get_or_insert("stone_brick_wall");
    let lan = world.palette.get_or_insert("lantern[hanging=false]");
    let water_id = world.palette.get_or_insert("water");
    let fern = world.palette.get_or_insert("fern");
    let moss_carp = world.palette.get_or_insert("moss_carpet");

    let mut visited: HashSet<(i32, i32)> = HashSet::new();
    let mut blocks = 0usize;
    let mut lantern_count = 0usize;
    let mut accum_dist = 0.0f32;
    let mut next_step_dist = 0.0f32;
    let mut next_lantern_dist = 4.0f32;

    for seg in pts.windows(2) {
        let (ax, ay_opt, az) = seg[0];
        let (bx, by_opt, bz) = seg[1];
        let slen = ((bx - ax).powi(2) + (bz - az).powi(2)).sqrt().max(0.5);
        let steps = (slen * 2.5).ceil() as i32;
        let nx = -(bz - az) / slen;
        let nz = (bx - ax) / slen;

        for s in 0..=steps {
            let t = s as f32 / steps as f32;
            let px = ax + (bx - ax) * t;
            let pz = az + (bz - az) * t;
            let py_hint = match (ay_opt, by_opt) {
                (Some(a), Some(b)) => Some(a + (b - a) * t),
                (Some(a), None) => Some(a),
                (None, Some(b)) => Some(b),
                (None, None) => None,
            };
            let step_d = slen / steps as f32;
            accum_dist += step_d;

            if style == "stepping_stones" {
                if accum_dist >= next_step_dist {
                    let ix = px.round() as i32;
                    let iz = pz.round() as i32;
                    if let Some(sy) = find_path_ground_y(world, ix, iz, py_hint) {
                        let is_water = world.get_id(ix, sy, iz) == water_id;
                        for (dx, dz) in [(0, 0), (1, 0), (0, 1)] {
                            if (dx + dz == 0 || hash2(ix + dx, iz + dz, seed) < 0.45)
                                && let Some(ty) =
                                    find_path_ground_y(world, ix + dx, iz + dz, Some(sy as f32))
                            {
                                world.set_id(
                                    ix + dx,
                                    ty,
                                    iz + dz,
                                    if is_water { msb } else { andesite },
                                );
                                if is_water {
                                    world.ground_down(ix + dx, ty, iz + dz, mcob, 6);
                                }
                                blocks += 1;
                            }
                        }
                    }
                    next_step_dist = accum_dist + 2.1 + hash2(ix, iz, seed.wrapping_add(13)) * 0.7;
                }
                continue;
            }

            let half_w = width * 0.5;
            let ir = (half_w + 1.2).ceil() as i32;
            for ox in -ir..=ir {
                for oz in -ir..=ir {
                    let wx = px.round() as i32 + ox;
                    let wz = pz.round() as i32 + oz;
                    let d = ((wx as f32 - px).powi(2) + (wz as f32 - pz).powi(2)).sqrt();
                    let n = hash2(wx, wz, seed.wrapping_add(47));
                    // Feathered organic edge (never a sterile ruler stripe!)
                    if d > half_w + (n - 0.5) * 0.75 {
                        continue;
                    }
                    if !visited.insert((wx, wz)) {
                        continue;
                    }
                    let Some(sy) = find_path_ground_y(world, wx, wz, py_hint) else {
                        continue;
                    };
                    let cur_id = world.get_id(wx, sy, wz);
                    let is_water = cur_id == water_id;

                    if style == "wooden_boardwalk" {
                        let deck_y = if is_water { sy + 1 } else { sy };
                        world.set_id(
                            wx,
                            deck_y,
                            wz,
                            if (wx + wz).rem_euclid(3) == 0 {
                                slab_w
                            } else {
                                planks
                            },
                        );
                        if is_water && (wx.rem_euclid(4) == 0 && wz.rem_euclid(2) == 0) {
                            world.ground_down(wx, deck_y - 1, wz, log, 8);
                        }
                        blocks += 1;
                    } else {
                        if is_water {
                            world.set_id(wx, sy, wz, msb);
                            world.ground_down(wx, sy, wz, mcob, 5);
                        } else {
                            let blk = match style {
                                "cobble" => {
                                    if n < 0.35 {
                                        cobble
                                    } else if n < 0.65 {
                                        mcob
                                    } else if n < 0.85 {
                                        andesite
                                    } else {
                                        gravel
                                    }
                                }
                                "gravel" => {
                                    if n < 0.55 {
                                        gravel
                                    } else if n < 0.82 {
                                        coarse
                                    } else {
                                        andesite
                                    }
                                }
                                _ => {
                                    // Weathered Jiangnan/classical flagstone
                                    if d > half_w * 0.78 && n < 0.45 {
                                        if n < 0.22 { coarse } else { mcob }
                                    } else if n < 0.34 {
                                        sb
                                    } else if n < 0.58 {
                                        csb
                                    } else if n < 0.76 {
                                        andesite
                                    } else {
                                        msb
                                    }
                                }
                            };
                            world.set_id(wx, sy, wz, blk);
                            // Clear wild grass right on the paved path surface
                            if sy < world.max_y_limit {
                                let above_bn = world
                                    .palette
                                    .vis(world.get_id(wx, sy + 1, wz))
                                    .base_name
                                    .as_str();
                                if matches!(
                                    above_bn,
                                    "short_grass" | "tall_grass" | "fern" | "dandelion" | "poppy"
                                ) {
                                    world.set_id(wx, sy + 1, wz, 0);
                                }
                            }
                        }
                        blocks += 1;
                    }
                }
            }

            // Border stone lanterns & mossy roadside accents every ~9 blocks (ONLY on open natural terrain!)
            if lanterns && accum_dist >= next_lantern_dist {
                let side = if lantern_count.is_multiple_of(2) {
                    1.0
                } else {
                    -1.0
                };
                let lx = (px + nx * (half_w + 1.4) * side).round() as i32;
                let lz = (pz + nz * (half_w + 1.4) * side).round() as i32;
                if let Some(lsy) = find_path_ground_y(world, lx, lz, py_hint)
                    && world.get_id(lx, lsy, lz) != water_id
                    && world.get_id(lx, lsy + 1, lz) == 0
                    && world.get_id(lx, lsy + 2, lz) == 0
                    && world.get_id(lx, lsy + 3, lz) == 0
                {
                    world.set_id(
                        lx,
                        lsy + 1,
                        lz,
                        if style == "wooden_boardwalk" {
                            post
                        } else {
                            wall_lan
                        },
                    );
                    world.set_id(lx, lsy + 2, lz, lan);
                    if world.get_id(lx + 1, lsy + 1, lz) == 0
                        && is_paveable_terrain(world, world.get_id(lx + 1, lsy, lz))
                    {
                        world.set_id(
                            lx + 1,
                            lsy + 1,
                            lz,
                            if lantern_count.is_multiple_of(2) {
                                fern
                            } else {
                                moss_carp
                            },
                        );
                    }
                    blocks += 2;
                    lantern_count += 1;
                }
                next_lantern_dist = accum_dist + 9.0;
            }
        }
    }

    // Touch stone_slab so palette doesn't warn unused
    let _ = stone_slab;

    json!({
        "kind": "garden_path",
        "style": style,
        "waypoints": pts.len(),
        "cells_paved": visited.len(),
        "lanterns_placed": lantern_count,
        "blocks_placed": blocks
    })
}

/// Scenic Garden Bridge Solver (`kind="garden_bridge" | "zigzag_bridge" | "timber_bridge"`).
/// Styles: `stone_arch` (江南青石拱桥), `timber_arch` (朱栏木拱桥), `zigzag_bridge` (九曲桥).
pub fn build_garden_bridge_with_report(world: &mut World, args: &Value) -> Value {
    let cx = j_i32(args, "cx", j_i32(args, "x", 0));
    let cz = j_i32(args, "cz", j_i32(args, "z", 0));
    let y0 = j_i32(args, "y", world.surface_y(cx, cz, None).max(63));
    let length = j_i32(args, "length", j_i32(args, "span", 15)).clamp(7, 45);
    let width = j_i32(args, "width", 4).clamp(3, 9);
    let arch_h = j_f32(args, "arch_height", (length as f32 * 0.22).clamp(2.0, 5.5)).clamp(1.0, 8.0);
    let axis = j_str(args, "axis", "x").to_lowercase();
    let raw_style = j_str(args, "style", j_str(args, "bridge_style", "stone_arch")).to_lowercase();
    let style = if raw_style.contains("zig")
        || raw_style.contains("曲桥")
        || j_str(args, "kind", "").contains("zigzag")
    {
        "zigzag_bridge"
    } else if raw_style.contains("timber")
        || raw_style.contains("wood")
        || raw_style.contains("木")
        || raw_style.contains("朱")
    {
        "timber_arch"
    } else {
        "stone_arch"
    };

    let along_z = axis == "z" || axis == "ns" || axis == "north" || axis == "south";
    let (dx_l, dz_l) = if along_z { (0, 1) } else { (1, 0) };
    let (dx_w, dz_w) = if along_z { (1, 0) } else { (0, 1) };
    let half_l = length / 2;
    let half_w = width / 2;

    let sb = world.palette.get_or_insert("stone_bricks");
    let sb_slab = world.palette.get_or_insert("stone_brick_slab[type=bottom]");
    let sb_slab_top = world.palette.get_or_insert("stone_brick_slab[type=top]");
    let sb_wall = world.palette.get_or_insert("stone_brick_wall");
    let chiseled = world.palette.get_or_insert("chiseled_stone_bricks");
    let planks = world.palette.get_or_insert("dark_oak_planks");
    let wood_slab = world.palette.get_or_insert("dark_oak_slab[type=bottom]");
    let red_rail = world.palette.get_or_insert("mangrove_fence");
    let timber_beam = world.palette.get_or_insert("stripped_dark_oak_log[axis=y]");
    let lan = world.palette.get_or_insert("lantern[hanging=false]");
    let mut blocks = 0usize;

    if style == "zigzag_bridge" {
        // Classic Nine-Turn Zigzag Garden Bridge (九曲桥) over lotus pond!
        let jog = (width + 1).clamp(3, 5);
        let seg1_end = -half_l / 3;
        let seg2_end = half_l / 3;
        let deck_y = y0 + 1;

        let mut place_deck = |w: &mut World, x: i32, z: i32, is_edge: bool, is_post: bool| {
            w.set_id(x, deck_y, z, if is_edge { sb } else { planks });
            blocks += 1;
            if is_post {
                w.set_id(x, deck_y + 1, z, chiseled);
                w.set_id(x, deck_y + 2, z, lan);
                w.ground_down(x, deck_y - 1, z, sb, 8);
                blocks += 2;
            } else if is_edge {
                w.set_id(x, deck_y + 1, z, sb_slab);
                blocks += 1;
            }
        };

        // 3 longitudinal spans + 2 perpendicular jogs
        for l in -half_l..=half_l {
            let lat_off = if l < seg1_end {
                -jog / 2
            } else if l <= seg2_end {
                jog / 2
            } else {
                -jog / 2
            };
            for w_off in -(half_w.min(1))..=(half_w.min(1)) {
                let bx = cx + dx_l * l + dx_w * (lat_off + w_off);
                let bz = cz + dz_l * l + dz_w * (lat_off + w_off);
                let edge = w_off.abs() == half_w.min(1);
                let post = edge && (l == -half_l || l == half_l || l == seg1_end || l == seg2_end);
                place_deck(world, bx, bz, edge, post);
            }
        }
        // Connect the two lateral jog steps smoothly
        for &joint_l in &[seg1_end, seg2_end] {
            for lat in (-jog / 2)..=(jog / 2) {
                for l_off in -1..=1 {
                    let bx = cx + dx_l * (joint_l + l_off) + dx_w * lat;
                    let bz = cz + dz_l * (joint_l + l_off) + dz_w * lat;
                    let edge = l_off.abs() == 1;
                    place_deck(world, bx, bz, edge, false);
                }
            }
        }
    } else {
        // Graceful Parabolic Arch Bridge (`stone_arch` or `timber_arch`)!
        let is_timber = style == "timber_arch";
        let deck_blk = if is_timber { planks } else { sb };
        let slab_blk = if is_timber { wood_slab } else { sb_slab };
        let rail_blk = if is_timber { red_rail } else { sb_wall };
        let pier_blk = if is_timber { timber_beam } else { sb };

        for l in -half_l..=half_l {
            let norm = l as f32 / half_l.max(1) as f32;
            let arch_f = (1.0 - norm * norm).max(0.0);
            let yf = y0 as f32 + arch_f * arch_h;
            let yi = yf.floor() as i32;
            let frac = yf - yi as f32;
            let is_abutment = l.abs() >= half_l - 1;
            let is_post = l == 0 || l.abs() == half_l || l.abs() == half_l / 2;

            for w_off in -half_w..=half_w {
                let bx = cx + dx_l * l + dx_w * w_off;
                let bz = cz + dz_l * l + dz_w * w_off;
                let is_edge = w_off.abs() == half_w;

                // Structural parabolic arch rib underneath deck
                world.set_id(
                    bx,
                    yi,
                    bz,
                    if is_edge || frac >= 0.45 {
                        deck_blk
                    } else {
                        sb_slab_top
                    },
                );
                if frac >= 0.5 && !is_edge {
                    world.set_id(bx, yi + 1, bz, slab_blk);
                    blocks += 1;
                }
                blocks += 1;

                // Grounded stone/timber abutments on both banks
                if is_abutment {
                    ground_onto_terrain(world, bx, yi - 1, bz, pier_blk, 8);
                } else if is_edge && l.abs() >= half_l - 3 {
                    // Graceful arch spandrel fill curving into banks
                    for sy in y0..yi {
                        world.set_id(bx, sy, bz, deck_blk);
                        blocks += 1;
                    }
                }

                // Clear headroom above deck so players walk smoothly across the arch!
                for cy in (yi + 2)..=(yi + 4) {
                    if cy <= world.max_y_limit {
                        let cid = world.get_id(bx, cy, bz);
                        if cid != 0 && world.palette.vis(cid).base_name == "water" {
                            world.set_id(bx, cy, bz, 0);
                        }
                    }
                }

                // Carved balustrade parapet & warm bridge lanterns
                if is_edge {
                    let rail_y = yi + 1;
                    world.set_id(bx, rail_y, bz, if is_post { chiseled } else { rail_blk });
                    blocks += 1;
                    if is_post {
                        world.set_id(bx, rail_y + 1, bz, lan);
                        blocks += 1;
                    }
                }
            }
        }
    }

    json!({
        "kind": "garden_bridge",
        "style": style,
        "center": [cx, y0, cz],
        "length": length,
        "width": width,
        "axis": if along_z { "z" } else { "x" },
        "blocks_placed": blocks
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn test_world() -> World {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let mut w = World::new(&assets);
        w.begin_tx("init_ground", false);
        let grass = w.palette.get_or_insert("grass_block");
        let dirt = w.palette.get_or_insert("dirt");
        for x in -32..=32 {
            for z in -32..=32 {
                w.set_id(x, 63, z, dirt);
                w.set_id(x, 64, z, grass);
            }
        }
        w.commit_tx();
        w
    }

    #[test]
    fn test_v114_botanical_trees_persistent_skeletons_and_species_variety() {
        let mut w = test_world();
        w.begin_tx("trees", false);
        let r_pine = build_custom_tree_with_report(
            &mut w,
            &json!({ "x": -12, "y": 65, "z": -8, "species": "迎客松", "h": 11, "seed": 101 }),
        );
        let r_willow = build_custom_tree_with_report(
            &mut w,
            &json!({ "x": 12, "y": 65, "z": -8, "species": "垂柳", "h": 11, "seed": 202 }),
        );
        let r_cherry = build_custom_tree_with_report(
            &mut w,
            &json!({ "x": -12, "y": 65, "z": 12, "species": "cherry", "h": 10, "seed": 303 }),
        );
        let r_maple = build_custom_tree_with_report(
            &mut w,
            &json!({ "x": 12, "y": 65, "z": 12, "species": "红枫", "h": 10, "seed": 404 }),
        );
        let r_bamboo = build_custom_tree_with_report(
            &mut w,
            &json!({ "x": 0, "y": 65, "z": 0, "species": "bamboo_grove", "h": 9, "seed": 505 }),
        );
        w.commit_tx();

        assert_eq!(r_pine["species"], "bonsai_pine");
        assert_eq!(r_willow["species"], "willow");
        assert_eq!(r_cherry["species"], "cherry");
        assert_eq!(r_maple["species"], "maple");
        assert_eq!(r_bamboo["species"], "bamboo_grove");

        for (lbl, rep) in [
            ("pine", &r_pine),
            ("willow", &r_willow),
            ("cherry", &r_cherry),
            ("maple", &r_maple),
        ] {
            assert!(
                rep["wood_blocks"].as_u64().unwrap() >= 15,
                "{} should have real wood skeleton: {}",
                lbl,
                rep
            );
            assert!(
                rep["leaf_blocks"].as_u64().unwrap() >= 60,
                "{} should have sculpted foliage: {}",
                lbl,
                rep
            );
        }
        assert!(r_bamboo["culms"].as_u64().unwrap() >= 6);

        // Verify EVERY placed *_leaves block carries `persistent=true` so leaves NEVER decay in survival MC!
        let mut leaf_total = 0usize;
        for x in -28..=28 {
            for z in -28..=28 {
                for y in 65..=92 {
                    let id = w.get_id(x, y, z);
                    if id != 0 {
                        let vis = w.palette.vis(id);
                        if vis.base_name.ends_with("_leaves") {
                            leaf_total += 1;
                            assert!(
                                vis.full_spec.contains("persistent=true"),
                                "Leaf at [{},{},{}] missing persistent=true: {}",
                                x,
                                y,
                                z,
                                vis.full_spec
                            );
                        }
                    }
                }
            }
        }
        assert!(
            leaf_total >= 400,
            "Expected >=400 persistent leaf blocks across 4 trees, got {}",
            leaf_total
        );
    }

    #[test]
    fn test_v114_garden_rock_waterfall_path_and_bridge_solvers() {
        let mut w = test_world();
        w.begin_tx("landscape", false);
        let r_rock = build_garden_rock_with_report(
            &mut w,
            &json!({ "x": -14, "y": 65, "z": -14, "style": "taihu", "h": 9, "mini_pine": true, "seed": 77 }),
        );
        let r_wf = build_waterfall_with_report(
            &mut w,
            &json!({ "x": 14, "z": -14, "y_top": 76, "y_bot": 64, "width": 4, "facing": "south", "tiers": 2, "seed": 88 }),
        );
        let r_path = build_garden_path_with_report(
            &mut w,
            &json!({ "x0": -16, "z0": 8, "x1": 16, "z1": 8, "width": 3, "style": "flagstone", "lanterns": true }),
        );
        let r_br = build_garden_bridge_with_report(
            &mut w,
            &json!({ "cx": 0, "y": 64, "cz": 18, "length": 15, "width": 4, "style": "stone_arch" }),
        );
        let r_zz = build_garden_bridge_with_report(
            &mut w,
            &json!({ "cx": 0, "y": 64, "cz": -2, "length": 13, "width": 3, "style": "zigzag_bridge" }),
        );
        w.commit_tx();

        assert!(r_rock["blocks_placed"].as_u64().unwrap() >= 60);
        assert!(
            r_rock["taihu_cavities_carved"].as_u64().unwrap() >= 1,
            "Taihu rock should carve real erosion holes: {}",
            r_rock
        );
        assert!(r_wf["blocks_placed"].as_u64().unwrap() >= 120);
        assert!(r_path["cells_paved"].as_u64().unwrap() >= 50);
        assert!(r_br["blocks_placed"].as_u64().unwrap() >= 60);
        assert!(r_zz["blocks_placed"].as_u64().unwrap() >= 40);
    }

    #[test]
    fn test_botanical_seeded_determinism_and_seed_variation() {
        let build_scene = |seed_base: u64| -> String {
            let mut w = test_world();
            w.begin_tx("botanical_det", false);
            build_custom_tree_with_report(
                &mut w,
                &json!({ "x": -10, "y": 65, "z": -6, "species": "bonsai_pine", "h": 10, "seed": seed_base }),
            );
            build_custom_tree_with_report(
                &mut w,
                &json!({ "x": 10, "y": 65, "z": -6, "species": "willow", "h": 10, "seed": seed_base + 1 }),
            );
            build_custom_tree_with_report(
                &mut w,
                &json!({ "x": 0, "y": 65, "z": 10, "species": "cherry", "h": 9, "seed": seed_base + 2 }),
            );
            build_garden_rock_with_report(
                &mut w,
                &json!({ "x": -6, "y": 65, "z": 8, "style": "taihu", "h": 7, "seed": seed_base + 3 }),
            );
            w.commit_tx();
            crate::recipe::compute_world_voxel_sha256(&w)
        };

        let h1 = build_scene(4242);
        let h2 = build_scene(4242);
        let h3 = build_scene(9876);
        assert_eq!(
            h1, h2,
            "Identical botanical seeds must yield bit-identical world SHA-256"
        );
        assert_ne!(
            h1, h3,
            "Distinct botanical seeds must produce genuinely distinct silhouettes"
        );
    }

    #[test]
    fn test_bridge_styles_axes_and_path_variants() {
        let mut w = test_world();
        w.begin_tx("bridges_and_paths", false);
        let r_timber_z = build_garden_bridge_with_report(
            &mut w,
            &json!({ "cx": -14, "y": 64, "cz": 0, "length": 13, "width": 3, "axis": "z", "style": "timber_arch" }),
        );
        let r_stone_x = build_garden_bridge_with_report(
            &mut w,
            &json!({ "cx": 12, "y": 64, "cz": 0, "length": 11, "width": 4, "axis": "x", "style": "stone_arch" }),
        );
        let r_boardwalk = build_garden_path_with_report(
            &mut w,
            &json!({ "x0": -18, "z0": -16, "x1": 18, "z1": -16, "width": 3, "style": "wooden_boardwalk", "lanterns": true }),
        );
        let r_cobble = build_garden_path_with_report(
            &mut w,
            &json!({ "x0": -18, "z0": 16, "x1": 18, "z1": 16, "width": 3, "style": "cobble", "lanterns": true }),
        );
        w.commit_tx();

        assert_eq!(r_timber_z["style"], "timber_arch");
        assert_eq!(r_timber_z["axis"], "z");
        assert!(r_timber_z["blocks_placed"].as_u64().unwrap() >= 45);
        assert_eq!(r_stone_x["style"], "stone_arch");
        assert_eq!(r_stone_x["axis"], "x");
        assert!(r_stone_x["blocks_placed"].as_u64().unwrap() >= 50);
        assert_eq!(r_boardwalk["style"], "wooden_boardwalk");
        assert!(r_boardwalk["cells_paved"].as_u64().unwrap() >= 50);
        assert!(r_boardwalk["lanterns_placed"].as_u64().unwrap() >= 1);
        assert_eq!(r_cobble["style"], "cobble");
        assert!(r_cobble["cells_paved"].as_u64().unwrap() >= 50);
    }

    #[test]
    fn test_waterfall_places_water_and_stays_bounded() {
        let mut w = test_world();
        w.begin_tx("wf_check", false);
        let rep = build_waterfall_with_report(
            &mut w,
            &json!({ "x": 0, "z": 0, "y_top": 74, "y_bot": 64, "width": 4, "facing": "south", "tiers": 2, "seed": 19 }),
        );
        w.commit_tx();
        assert!(rep["blocks_placed"].as_u64().unwrap() >= 100);

        let mut water_in_bounds = 0usize;
        let mut rock_blocks = 0usize;
        for x in -14..=14 {
            for z in -14..=14 {
                for y in 63..=78 {
                    let id = w.get_id(x, y, z);
                    if id == 0 {
                        continue;
                    }
                    let bn = w.palette.vis(id).base_name.as_str();
                    if bn == "water" {
                        water_in_bounds += 1;
                    } else if bn.contains("stone")
                        || bn.contains("andesite")
                        || bn.contains("cobblestone")
                    {
                        rock_blocks += 1;
                    }
                }
            }
        }
        assert!(
            water_in_bounds >= 20,
            "Waterfall must emit continuous water blocks, got {water_in_bounds}"
        );
        assert!(
            rock_blocks >= 40,
            "Waterfall must build stone cliff backdrop & basin, got {rock_blocks}"
        );
        // Far perimeter must remain uncontaminated by water
        for x in [-28, 28] {
            for z in -28..=28 {
                let id = w.get_id(x, 65, z);
                assert_ne!(
                    if id == 0 {
                        ""
                    } else {
                        w.palette.vis(id).base_name.as_str()
                    },
                    "water",
                    "Waterfall water must not leak to perimeter ({x}, 65, {z})"
                );
            }
        }
    }
}
