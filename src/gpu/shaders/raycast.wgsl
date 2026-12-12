struct GpuBlockVis {
    tiles_ts: u32,
    tile_b_shape: u32,
    flags: u32,
    rgb: u32,
    custom_offset: u32,
    custom_count: u32,
    water_tile: u32,
    _pad1: u32,
};

struct GpuModelBox {
    bmin_rot: vec4<f32>,
    bmax_pad: vec4<f32>,
    rot_r0_tx: vec4<f32>,
    rot_r1_ty: vec4<f32>,
    rot_r2_tz: vec4<f32>,
    face_meta0: vec4<u32>,
    face_meta1: vec4<u32>,
    face_uv: array<vec4<f32>, 6>,
};

struct Uniforms {
    cam: vec4<f32>,
    fwd: vec4<f32>,
    right: vec4<f32>,
    up: vec4<f32>,
    sun: vec4<f32>,
    grid_min: vec4<i32>,
    grid_dim: vec4<u32>,
    img_cfg: vec4<u32>,
    bmin: vec4<f32>,
    bmax: vec4<f32>,
    studio0: vec4<f32>,
    studio1: vec4<f32>,
    studio2: vec4<f32>,
    studio3: vec4<f32>,
    tile_cfg: vec4<u32>,
    lights_pos: array<vec4<f32>, 64>,
    lights_col: array<vec4<f32>, 64>,
};

@group(0) @binding(0) var<uniform> U: Uniforms;
@group(0) @binding(1) var<storage, read> page_table: array<u32>;
@group(0) @binding(2) var<storage, read> section_blocks: array<u32>;
@group(0) @binding(3) var<storage, read> palette: array<GpuBlockVis>;
@group(0) @binding(4) var<storage, read> atlas: array<u32>;
@group(0) @binding(5) var<storage, read_write> out_pixels: array<u32>;
@group(0) @binding(6) var<storage, read> custom_boxes: array<GpuModelBox>;

fn div_floor16(v: i32) -> i32 {
    return v >> 4u;
}
fn mod16(v: i32) -> u32 {
    return u32(v & 15);
}

fn lookup_section(cx: i32, sy: i32, cz: i32) -> u32 {
    let gx = cx - U.grid_min.x;
    let gy = sy - U.grid_min.y;
    let gz = cz - U.grid_min.z;
    if (gx < 0 || gy < 0 || gz < 0) {
        return 0xFFFFFFFFu;
    }
    let ux = u32(gx);
    let uy = u32(gy);
    let uz = u32(gz);
    if (ux >= U.grid_dim.x || uy >= U.grid_dim.y || uz >= U.grid_dim.z) {
        return 0xFFFFFFFFu;
    }
    return page_table[(uy * U.grid_dim.z + uz) * U.grid_dim.x + ux];
}

fn read_block_in_sec(pool_idx: u32, lx: u32, ly: u32, lz: u32) -> u32 {
    let idx = (ly << 8u) | (lz << 4u) | lx;
    let packed = section_blocks[pool_idx * 2048u + (idx >> 1u)];
    if ((idx & 1u) == 0u) {
        return packed & 0xFFFFu;
    }
    return packed >> 16u;
}

fn get_block_id(x: i32, y: i32, z: i32) -> u32 {
    let pool = lookup_section(div_floor16(x), div_floor16(y), div_floor16(z));
    if (pool == 0xFFFFFFFFu) {
        return 0u;
    }
    return read_block_in_sec(pool, mod16(x), mod16(y), mod16(z));
}

fn next_cell16_t(o: f32, d: f32, cell: i32) -> f32 {
    if (abs(d) < 1e-7) {
        return 1e9;
    }
    if (d > 0.0) {
        return (f32((cell + 1) * 16) - o) / d;
    }
    return (f32(cell * 16) - o) / d;
}

fn sky_color(dy: f32, sun_dot: f32, mode: i32) -> vec3<f32> {
    var zenith = vec3<f32>(0.28, 0.56, 0.92);
    var horizon = vec3<f32>(0.76, 0.87, 0.97);
    var sun_col = vec3<f32>(1.0, 0.97, 0.86);
    if (mode == 1) {
        zenith = vec3<f32>(0.24, 0.28, 0.56);
        horizon = vec3<f32>(0.94, 0.56, 0.44);
        sun_col = vec3<f32>(1.0, 0.85, 0.55);
    } else if (mode == 2) {
        zenith = vec3<f32>(0.06, 0.09, 0.22);
        horizon = vec3<f32>(0.22, 0.20, 0.42);
        sun_col = vec3<f32>(0.85, 0.88, 1.0);
    } else if (mode == 3) {
        zenith = vec3<f32>(0.03, 0.05, 0.12);
        horizon = vec3<f32>(0.08, 0.11, 0.22);
        sun_col = vec3<f32>(0.82, 0.86, 1.0);
    }
    let t = pow(max(dy, 0.0), 0.55);
    var c = mix(horizon, zenith, t);
    if (sun_dot > 0.96) {
        let g = (sun_dot - 0.96) / 0.04;
        c = mix(c, sun_col, g * g);
    }
    return c;
}

fn is_ao_occluder(x: i32, y: i32, z: i32) -> bool {
    if (y > i32(U.bmax.w)) { return false; }
    let id = get_block_id(x, y, z);
    if (id == 0u) { return false; }
    return (palette[id].flags & 8u) != 0u;
}

fn compute_voxel_ao(ix: i32, iy: i32, iz: i32, axis: u32, sgn: f32, fu: vec3<f32>) -> f32 {
    let si = select(-1, 1, sgn > 0.0);
    var ox = ix; var oy = iy; var oz = iz;
    var u = fu.x; var v = fu.z;
    var t1 = vec3<i32>(1, 0, 0);
    var t2 = vec3<i32>(0, 0, 1);
    if (axis == 1u) {
        oy = iy + si;
        u = fu.x; v = fu.z;
        t1 = vec3<i32>(1, 0, 0); t2 = vec3<i32>(0, 0, 1);
    } else if (axis == 0u) {
        ox = ix + si;
        u = fu.y; v = fu.z;
        t1 = vec3<i32>(0, 1, 0); t2 = vec3<i32>(0, 0, 1);
    } else {
        oz = iz + si;
        u = fu.x; v = fu.y;
        t1 = vec3<i32>(1, 0, 0); t2 = vec3<i32>(0, 1, 0);
    }
    let s1 = select(1, -1, u < 0.5);
    let s2 = select(1, -1, v < 0.5);
    let w1 = abs(u - 0.5) * 2.0;
    let w2 = abs(v - 0.5) * 2.0;
    let d1 = t1 * s1;
    let d2 = t2 * s2;
    let o1 = is_ao_occluder(ox + d1.x, oy + d1.y, oz + d1.z);
    let o2 = is_ao_occluder(ox + d2.x, oy + d2.y, oz + d2.z);
    let oc = is_ao_occluder(ox + d1.x + d2.x, oy + d1.y + d2.y, oz + d1.z + d2.z);
    var dark = 0.0;
    if (o1) { dark = dark + w1 * 0.25; }
    if (o2) { dark = dark + w2 * 0.25; }
    if (oc || (o1 && o2)) { dark = dark + w1 * w2 * 0.16; }
    return clamp(1.0 - dark, 0.46, 1.0);
}

fn apply_camera_tint(rgb: vec3<f32>, flags: u32, axis: u32, sgn: f32) -> vec3<f32> {
    let tc = (flags >> 4u) & 7u;
    if (tc == 0u) { return rgb; }
    // Grayscale-aware tinting: if atlas tile is already pre-tinted green, preserve its crisp authentic MC color
    // without double-darkening; if a grayscale Mojang texture is sampled, apply full biome green tint!
    let chroma = max(abs(rgb.r - rgb.g), max(abs(rgb.g - rgb.b), abs(rgb.r - rgb.b)));
    if (chroma > 0.06) { return rgb; }
    if (tc == 1u) {
        if (axis == 1u && sgn > 0.0) { return rgb * vec3<f32>(0.55, 0.84, 0.41); }
        return rgb;
    }
    if (tc == 2u) { return rgb * vec3<f32>(0.55, 0.84, 0.41); }
    if (tc == 3u) { return rgb * vec3<f32>(0.48, 0.78, 0.34); }
    if (tc == 4u) { return rgb * vec3<f32>(0.38, 0.60, 0.38); }
    if (tc == 5u) { return rgb * vec3<f32>(0.50, 0.66, 0.33); }
    return rgb;
}

fn gather_point_lights(hp: vec3<f32>, nrm: vec3<f32>, time_mode: i32) -> vec3<f32> {
    let n_lights = u32(clamp(U.bmin.w, 0.0, 64.0));
    if (n_lights == 0u) { return vec3<f32>(0.0); }
    var boost = 0.55;
    if (time_mode == 1) { boost = 0.95; }
    else if (time_mode == 2) { boost = 1.32; }
    else if (time_mode == 3) { boost = 1.55; }
    var acc = vec3<f32>(0.0);
    let sp = hp + nrm * 0.18;
    for (var i = 0u; i < n_lights; i = i + 1u) {
        let lp = U.lights_pos[i];
        let lc = U.lights_col[i];
        let rad = lp.w;
        let lv = lp.xyz - sp;
        let d2 = dot(lv, lv);
        if (d2 >= rad * rad) { continue; }
        let d = max(sqrt(d2), 0.18);
        let ld = lv / d;
        let ndotl = max(dot(nrm, ld), 0.18);
        var occ = 1.0;
        if (d > 1.7) {
            let mid = sp + lv * 0.5;
            if (is_ao_occluder(i32(floor(mid.x)), i32(floor(mid.y)), i32(floor(mid.z)))) {
                occ = 0.15;
            }
        }
        let u_att = 1.0 - d / rad;
        let att = (u_att * u_att) / (1.0 + 0.12 * d2);
        acc = acc + lc.rgb * (lc.w * att * ndotl * occ * boost);
    }
    return min(acc, vec3<f32>(1.35));
}

fn sample_atlas(tile_idx: u32, u: f32, v: f32) -> vec4<f32> {
    let cols = U.grid_dim.w;
    let tpx = U.img_cfg.z;
    let apx = U.img_cfg.w;
    let tx = tile_idx % cols;
    let ty = tile_idx / cols;
    let px = u32(clamp(u, 0.0, 0.9999) * f32(tpx));
    let py = u32(clamp(v, 0.0, 0.9999) * f32(tpx));
    let ax = tx * tpx + px;
    let ay = ty * tpx + py;
    let off = ay * apx + ax;
    let p = atlas[min(off, arrayLength(&atlas) - 1u)];
    return vec4<f32>(
        f32(p & 255u) / 255.0,
        f32((p >> 8u) & 255u) / 255.0,
        f32((p >> 16u) & 255u) / 255.0,
        f32((p >> 24u) & 255u) / 255.0
    );
}

fn trace_shadow(o: vec3<f32>, sun: vec3<f32>, max_d: f32) -> f32 {
    var ix = i32(floor(o.x));
    var iy = i32(floor(o.y));
    var iz = i32(floor(o.z));
    let sx = select(-1, 1, sun.x >= 0.0);
    let sy = select(-1, 1, sun.y >= 0.0);
    let sz = select(-1, 1, sun.z >= 0.0);
    let tdx = select(1e9, abs(1.0 / sun.x), abs(sun.x) > 1e-6);
    let tdy = select(1e9, abs(1.0 / sun.y), abs(sun.y) > 1e-6);
    let tdz = select(1e9, abs(1.0 / sun.z), abs(sun.z) > 1e-6);
    var tmx = select((o.x - f32(ix)) * tdx, (f32(ix + 1) - o.x) * tdx, sun.x > 0.0);
    var tmy = select((o.y - f32(iy)) * tdy, (f32(iy + 1) - o.y) * tdy, sun.y > 0.0);
    var tmz = select((o.z - f32(iz)) * tdz, (f32(iz + 1) - o.z) * tdz, sun.z > 0.0);

    var dist = 0.0;
    for (var i = 0u; i < 128u; i = i + 1u) {
        if (dist > max_d) { break; }
        if (tmx < tmy && tmx < tmz) {
            dist = tmx; ix = ix + sx; tmx = tmx + tdx;
        } else if (tmy < tmz) {
            dist = tmy; iy = iy + sy; tmy = tmy + tdy;
        } else {
            dist = tmz; iz = iz + sz; tmz = tmz + tdz;
        }
        if (iy > i32(U.bmax.w)) { break; }
        let id = get_block_id(ix, iy, iz);
        if (id != 0u) {
            let v = palette[id];
            let sh_id = (v.tile_b_shape >> 16u) & 255u;
            if ((v.flags & 8u) != 0u || (v.flags & 128u) != 0u || sh_id == 1u || sh_id == 2u || sh_id == 3u) {
                return 0.58;
            }
            if ((v.flags & 4u) == 0u && (v.flags & 1u) == 0u && sh_id == 0u) {
                // Alpha-cutout full cubes (leaves, grates) cast softer dappled shadow!
                return 0.72;
            }
        }
    }
    return 1.0;
}

struct SubHit {
    hit: bool,
    t: f32,
    axis: u32,
    sgn: f32,
};

fn intersect_box(lo: vec3<f32>, rd: vec3<f32>, b0: vec3<f32>, b1: vec3<f32>, tmin_in: f32, tmax_in: f32) -> SubHit {
    var box_en = -1e30;
    var box_ex = 1e30;
    var h_ax = 1u;
    var h_sg = 1.0;

    for (var a = 0u; a < 3u; a = a + 1u) {
        let rv = rd[a];
        let ov = lo[a];
        if (abs(rv) < 1e-7) {
            if (ov < b0[a] || ov > b1[a]) {
                return SubHit(false, 0.0, 1u, 1.0);
            }
        } else {
            let inv = 1.0 / rv;
            var t0 = (b0[a] - ov) * inv;
            var t1 = (b1[a] - ov) * inv;
            var sg = -1.0;
            if (t0 > t1) {
                let tmp = t0; t0 = t1; t1 = tmp; sg = 1.0;
            }
            if (t0 > box_en) {
                box_en = t0; h_ax = a; h_sg = sg;
            }
            box_ex = min(box_ex, t1);
            if (box_en > box_ex) {
                return SubHit(false, 0.0, 1u, 1.0);
            }
        }
    }
    if (box_ex < tmin_in || box_en > tmax_in) {
        return SubHit(false, 0.0, 1u, 1.0);
    }
    return SubHit(true, max(box_en, tmin_in), h_ax, h_sg);
}

fn shape_connects_gpu(my_sh: u32, wx: i32, wy: i32, wz: i32) -> bool {
    if (wy > i32(U.bmax.w)) { return false; }
    let nid = get_block_id(wx, wy, wz);
    if (nid == 0u) { return false; }
    let nv = palette[nid];
    if ((nv.flags & 4u) != 0u) { return false; } // water
    let n_full = (nv.flags & 8u) != 0u;
    let n_sh = (nv.tile_b_shape >> 16u) & 255u;
    if (my_sh == 4u) { // WallPost
        return n_full || n_sh == 4u || n_sh == 5u || n_sh == 6u || n_sh == 20u;
    }
    if (my_sh == 5u) { // FencePost
        return n_full || n_sh == 5u || n_sh == 4u || n_sh == 20u;
    }
    if (my_sh == 6u) { // PaneThin (glass panes, iron/copper bars)
        return n_full || n_sh == 6u || n_sh == 4u || (((nv.flags & 1u) != 0u) && n_sh == 0u);
    }
    return false;
}

fn wall_tall_above_gpu(wx: i32, wy: i32, wz: i32) -> bool {
    if (wy > i32(U.bmax.w)) { return false; }
    let nid = get_block_id(wx, wy, wz);
    if (nid == 0u) { return false; }
    let nv = palette[nid];
    let n_full = (nv.flags & 8u) != 0u;
    let n_sh = (nv.tile_b_shape >> 16u) & 255u;
    return n_full || n_sh == 4u;
}

fn test_subblock(shape_bits: u32, ix: i32, iy: i32, iz: i32, lo: vec3<f32>, rd: vec3<f32>, tmin_b: f32, tmax_b: f32) -> SubHit {
    let sh = shape_bits & 255u;
    let facing = (shape_bits >> 8u) & 3u;
    let flag_top = ((shape_bits >> 10u) & 1u) != 0u;
    let flag_open = ((shape_bits >> 11u) & 1u) != 0u;
    if (sh == 1u) { // SlabBottom
        return intersect_box(lo, rd, vec3<f32>(0.0, 0.0, 0.0), vec3<f32>(1.0, 0.5, 1.0), tmin_b, tmax_b);
    }
    if (sh == 2u) { // SlabTop
        return intersect_box(lo, rd, vec3<f32>(0.0, 0.5, 0.0), vec3<f32>(1.0, 1.0, 1.0), tmin_b, tmax_b);
    }
    if (sh == 3u) { // Stair (straight + outer/inner corners!)
        let skind = (shape_bits >> 12u) & 7u;
        let by0 = select(0.0, 0.5, flag_top);
        let by1 = select(0.5, 1.0, flag_top);
        let sy0 = select(0.5, 0.0, flag_top);
        let sy1 = select(1.0, 0.5, flag_top);
        var best = intersect_box(lo, rd, vec3<f32>(0.0, by0, 0.0), vec3<f32>(1.0, by1, 1.0), tmin_b, tmax_b);
        var sb0 = vec3<f32>(0.0, sy0, 0.0);
        var sb1 = vec3<f32>(1.0, sy1, 0.5);
        if (facing == 1u) { sb0 = vec3<f32>(0.0, sy0, 0.5); sb1 = vec3<f32>(1.0, sy1, 1.0); }
        else if (facing == 2u) { sb0 = vec3<f32>(0.0, sy0, 0.0); sb1 = vec3<f32>(0.5, sy1, 1.0); }
        else if (facing == 3u) { sb0 = vec3<f32>(0.5, sy0, 0.0); sb1 = vec3<f32>(1.0, sy1, 1.0); }
        if (skind == 1u) { // outer_left
            if (facing == 0u) { sb0 = vec3<f32>(0.0, sy0, 0.0); sb1 = vec3<f32>(0.5, sy1, 0.5); }
            else if (facing == 1u) { sb0 = vec3<f32>(0.5, sy0, 0.5); sb1 = vec3<f32>(1.0, sy1, 1.0); }
            else if (facing == 2u) { sb0 = vec3<f32>(0.0, sy0, 0.5); sb1 = vec3<f32>(0.5, sy1, 1.0); }
            else { sb0 = vec3<f32>(0.5, sy0, 0.0); sb1 = vec3<f32>(1.0, sy1, 0.5); }
        } else if (skind == 2u) { // outer_right
            if (facing == 0u) { sb0 = vec3<f32>(0.5, sy0, 0.0); sb1 = vec3<f32>(1.0, sy1, 0.5); }
            else if (facing == 1u) { sb0 = vec3<f32>(0.0, sy0, 0.5); sb1 = vec3<f32>(0.5, sy1, 1.0); }
            else if (facing == 2u) { sb0 = vec3<f32>(0.0, sy0, 0.0); sb1 = vec3<f32>(0.5, sy1, 0.5); }
            else { sb0 = vec3<f32>(0.5, sy0, 0.5); sb1 = vec3<f32>(1.0, sy1, 1.0); }
        }
        let h2 = intersect_box(lo, rd, sb0, sb1, tmin_b, tmax_b);
        if (h2.hit && (!best.hit || h2.t < best.t)) { best = h2; }
        if (skind == 3u || skind == 4u) { // inner_left / inner_right extra corner
            var cb0 = vec3<f32>(0.0, sy0, 0.5);
            var cb1 = vec3<f32>(0.5, sy1, 1.0);
            if (skind == 3u) {
                if (facing == 1u) { cb0 = vec3<f32>(0.5, sy0, 0.0); cb1 = vec3<f32>(1.0, sy1, 0.5); }
                else if (facing == 2u) { cb0 = vec3<f32>(0.5, sy0, 0.5); cb1 = vec3<f32>(1.0, sy1, 1.0); }
                else if (facing == 3u) { cb0 = vec3<f32>(0.0, sy0, 0.0); cb1 = vec3<f32>(0.5, sy1, 0.5); }
            } else {
                if (facing == 0u) { cb0 = vec3<f32>(0.5, sy0, 0.5); cb1 = vec3<f32>(1.0, sy1, 1.0); }
                else if (facing == 1u) { cb0 = vec3<f32>(0.0, sy0, 0.0); cb1 = vec3<f32>(0.5, sy1, 0.5); }
                else if (facing == 2u) { cb0 = vec3<f32>(0.5, sy0, 0.0); cb1 = vec3<f32>(1.0, sy1, 0.5); }
                else { cb0 = vec3<f32>(0.0, sy0, 0.5); cb1 = vec3<f32>(0.5, sy1, 1.0); }
            }
            let h3 = intersect_box(lo, rd, cb0, cb1, tmin_b, tmax_b);
            if (h3.hit && (!best.hit || h3.t < best.t)) { best = h3; }
        }
        return best;
    }
    if (sh == 4u) { // WallPost (authentic 4-way horizontal + tall vertical stacking connections!)
        let cxn = shape_connects_gpu(4u, ix - 1, iy, iz);
        let cxp = shape_connects_gpu(4u, ix + 1, iy, iz);
        let czn = shape_connects_gpu(4u, ix, iy, iz - 1);
        let czp = shape_connects_gpu(4u, ix, iy, iz + 1);
        let wy1 = select(0.875, 1.0, wall_tall_above_gpu(ix, iy + 1, iz));
        if (cxn && cxp && !czn && !czp) {
            return intersect_box(lo, rd, vec3<f32>(0.0, 0.0, 0.3125), vec3<f32>(1.0, wy1, 0.6875), tmin_b, tmax_b);
        }
        if (czn && czp && !cxn && !cxp) {
            return intersect_box(lo, rd, vec3<f32>(0.3125, 0.0, 0.0), vec3<f32>(0.6875, wy1, 1.0), tmin_b, tmax_b);
        }
        var best = intersect_box(lo, rd, vec3<f32>(0.25, 0.0, 0.25), vec3<f32>(0.75, 1.0, 0.75), tmin_b, tmax_b);
        if (cxn) {
            let h = intersect_box(lo, rd, vec3<f32>(0.0, 0.0, 0.3125), vec3<f32>(0.25, wy1, 0.6875), tmin_b, tmax_b);
            if (h.hit && (!best.hit || h.t < best.t)) { best = h; }
        }
        if (cxp) {
            let h = intersect_box(lo, rd, vec3<f32>(0.75, 0.0, 0.3125), vec3<f32>(1.0, wy1, 0.6875), tmin_b, tmax_b);
            if (h.hit && (!best.hit || h.t < best.t)) { best = h; }
        }
        if (czn) {
            let h = intersect_box(lo, rd, vec3<f32>(0.3125, 0.0, 0.0), vec3<f32>(0.6875, wy1, 0.25), tmin_b, tmax_b);
            if (h.hit && (!best.hit || h.t < best.t)) { best = h; }
        }
        if (czp) {
            let h = intersect_box(lo, rd, vec3<f32>(0.3125, 0.0, 0.75), vec3<f32>(0.6875, wy1, 1.0), tmin_b, tmax_b);
            if (h.hit && (!best.hit || h.t < best.t)) { best = h; }
        }
        return best;
    }
    if (sh == 5u) { // FencePost (center post + authentic upper & lower horizontal rails!)
        let cxn = shape_connects_gpu(5u, ix - 1, iy, iz);
        let cxp = shape_connects_gpu(5u, ix + 1, iy, iz);
        let czn = shape_connects_gpu(5u, ix, iy, iz - 1);
        let czp = shape_connects_gpu(5u, ix, iy, iz + 1);
        var best = intersect_box(lo, rd, vec3<f32>(0.375, 0.0, 0.375), vec3<f32>(0.625, 1.0, 0.625), tmin_b, tmax_b);
        if (cxn) {
            let h1 = intersect_box(lo, rd, vec3<f32>(0.0, 0.375, 0.4375), vec3<f32>(0.375, 0.5625, 0.5625), tmin_b, tmax_b);
            if (h1.hit && (!best.hit || h1.t < best.t)) { best = h1; }
            let h2 = intersect_box(lo, rd, vec3<f32>(0.0, 0.75, 0.4375), vec3<f32>(0.375, 0.9375, 0.5625), tmin_b, tmax_b);
            if (h2.hit && (!best.hit || h2.t < best.t)) { best = h2; }
        }
        if (cxp) {
            let h1 = intersect_box(lo, rd, vec3<f32>(0.625, 0.375, 0.4375), vec3<f32>(1.0, 0.5625, 0.5625), tmin_b, tmax_b);
            if (h1.hit && (!best.hit || h1.t < best.t)) { best = h1; }
            let h2 = intersect_box(lo, rd, vec3<f32>(0.625, 0.75, 0.4375), vec3<f32>(1.0, 0.9375, 0.5625), tmin_b, tmax_b);
            if (h2.hit && (!best.hit || h2.t < best.t)) { best = h2; }
        }
        if (czn) {
            let h1 = intersect_box(lo, rd, vec3<f32>(0.4375, 0.375, 0.0), vec3<f32>(0.5625, 0.5625, 0.375), tmin_b, tmax_b);
            if (h1.hit && (!best.hit || h1.t < best.t)) { best = h1; }
            let h2 = intersect_box(lo, rd, vec3<f32>(0.4375, 0.75, 0.0), vec3<f32>(0.5625, 0.9375, 0.375), tmin_b, tmax_b);
            if (h2.hit && (!best.hit || h2.t < best.t)) { best = h2; }
        }
        if (czp) {
            let h1 = intersect_box(lo, rd, vec3<f32>(0.4375, 0.375, 0.625), vec3<f32>(0.5625, 0.5625, 1.0), tmin_b, tmax_b);
            if (h1.hit && (!best.hit || h1.t < best.t)) { best = h1; }
            let h2 = intersect_box(lo, rd, vec3<f32>(0.4375, 0.75, 0.625), vec3<f32>(0.5625, 0.9375, 1.0), tmin_b, tmax_b);
            if (h2.hit && (!best.hit || h2.t < best.t)) { best = h2; }
        }
        return best;
    }
    if (sh == 6u) { // PaneThin (glass panes, iron bars, copper bars — full 4-way connected sheets!)
        let cxn = shape_connects_gpu(6u, ix - 1, iy, iz);
        let cxp = shape_connects_gpu(6u, ix + 1, iy, iz);
        let czn = shape_connects_gpu(6u, ix, iy, iz - 1);
        let czp = shape_connects_gpu(6u, ix, iy, iz + 1);
        var best = intersect_box(lo, rd, vec3<f32>(0.4375, 0.0, 0.4375), vec3<f32>(0.5625, 1.0, 0.5625), tmin_b, tmax_b);
        if (cxn) {
            let h = intersect_box(lo, rd, vec3<f32>(0.0, 0.0, 0.4375), vec3<f32>(0.4375, 1.0, 0.5625), tmin_b, tmax_b);
            if (h.hit && (!best.hit || h.t < best.t)) { best = h; }
        }
        if (cxp) {
            let h = intersect_box(lo, rd, vec3<f32>(0.5625, 0.0, 0.4375), vec3<f32>(1.0, 1.0, 0.5625), tmin_b, tmax_b);
            if (h.hit && (!best.hit || h.t < best.t)) { best = h; }
        }
        if (czn) {
            let h = intersect_box(lo, rd, vec3<f32>(0.4375, 0.0, 0.0), vec3<f32>(0.5625, 1.0, 0.4375), tmin_b, tmax_b);
            if (h.hit && (!best.hit || h.t < best.t)) { best = h; }
        }
        if (czp) {
            let h = intersect_box(lo, rd, vec3<f32>(0.4375, 0.0, 0.5625), vec3<f32>(0.5625, 1.0, 1.0), tmin_b, tmax_b);
            if (h.hit && (!best.hit || h.t < best.t)) { best = h; }
        }
        return best;
    }
    if (sh == 7u) { // Lantern
        let y0 = select(0.0, 0.06, flag_top);
        let y1 = select(0.56, 0.62, flag_top);
        return intersect_box(lo, rd, vec3<f32>(0.31, y0, 0.31), vec3<f32>(0.69, y1, 0.69), tmin_b, tmax_b);
    }
    if (sh == 8u || sh == 9u) { // ChainRod / EndRod (axis: 0=y, 1=x, 2=z)
        if (facing == 1u) { return intersect_box(lo, rd, vec3<f32>(0.0, 0.40, 0.40), vec3<f32>(1.0, 0.60, 0.60), tmin_b, tmax_b); }
        if (facing == 2u) { return intersect_box(lo, rd, vec3<f32>(0.40, 0.40, 0.0), vec3<f32>(0.60, 0.60, 1.0), tmin_b, tmax_b); }
        return intersect_box(lo, rd, vec3<f32>(0.40, 0.0, 0.40), vec3<f32>(0.60, 1.0, 0.60), tmin_b, tmax_b);
    }
    if (sh == 10u) { // Carpet
        return intersect_box(lo, rd, vec3<f32>(0.0, 0.0, 0.0), vec3<f32>(1.0, 0.0625, 1.0), tmin_b, tmax_b);
    }
    if (sh == 11u) { // Torch
        return intersect_box(lo, rd, vec3<f32>(0.43, 0.0, 0.43), vec3<f32>(0.57, 0.62, 0.57), tmin_b, tmax_b);
    }
    if (sh == 13u) { // Trapdoor
        if (!flag_open) {
            if (flag_top) { return intersect_box(lo, rd, vec3<f32>(0.0, 0.8125, 0.0), vec3<f32>(1.0, 1.0, 1.0), tmin_b, tmax_b); }
            return intersect_box(lo, rd, vec3<f32>(0.0, 0.0, 0.0), vec3<f32>(1.0, 0.1875, 1.0), tmin_b, tmax_b);
        }
        if (facing == 1u) { return intersect_box(lo, rd, vec3<f32>(0.0, 0.0, 0.0), vec3<f32>(1.0, 1.0, 0.1875), tmin_b, tmax_b); }
        if (facing == 2u) { return intersect_box(lo, rd, vec3<f32>(0.8125, 0.0, 0.0), vec3<f32>(1.0, 1.0, 1.0), tmin_b, tmax_b); }
        if (facing == 3u) { return intersect_box(lo, rd, vec3<f32>(0.0, 0.0, 0.0), vec3<f32>(0.1875, 1.0, 1.0), tmin_b, tmax_b); }
        return intersect_box(lo, rd, vec3<f32>(0.0, 0.0, 0.8125), vec3<f32>(1.0, 1.0, 1.0), tmin_b, tmax_b);
    }
    if (sh == 14u || sh == 18u) { // Door / WallFlat
        let eff = select(facing, (facing + 2u) & 3u, sh == 14u && flag_open);
        let th = select(0.05, 0.1875, sh == 14u);
        if (eff == 1u) { return intersect_box(lo, rd, vec3<f32>(0.0, 0.0, 0.0), vec3<f32>(1.0, 1.0, th), tmin_b, tmax_b); }
        if (eff == 2u) { return intersect_box(lo, rd, vec3<f32>(1.0 - th, 0.0, 0.0), vec3<f32>(1.0, 1.0, 1.0), tmin_b, tmax_b); }
        if (eff == 3u) { return intersect_box(lo, rd, vec3<f32>(0.0, 0.0, 0.0), vec3<f32>(th, 1.0, 1.0), tmin_b, tmax_b); }
        return intersect_box(lo, rd, vec3<f32>(0.0, 0.0, 1.0 - th), vec3<f32>(1.0, 1.0, 1.0), tmin_b, tmax_b);
    }
    if (sh == 15u || sh == 16u) { // Sign / Banner
        let y0 = select(0.0, 0.25, sh == 15u);
        let y1 = select(0.94, 0.75, sh == 15u);
        if (flag_top) { // wall variant
            if (facing == 1u) { return intersect_box(lo, rd, vec3<f32>(0.06, y0, 0.0), vec3<f32>(0.94, y1, 0.13), tmin_b, tmax_b); }
            if (facing == 2u) { return intersect_box(lo, rd, vec3<f32>(0.87, y0, 0.06), vec3<f32>(1.0, y1, 0.94), tmin_b, tmax_b); }
            if (facing == 3u) { return intersect_box(lo, rd, vec3<f32>(0.0, y0, 0.06), vec3<f32>(0.13, y1, 0.94), tmin_b, tmax_b); }
            return intersect_box(lo, rd, vec3<f32>(0.06, y0, 0.87), vec3<f32>(0.94, y1, 1.0), tmin_b, tmax_b);
        }
        return intersect_box(lo, rd, vec3<f32>(0.06, 0.12, 0.43), vec3<f32>(0.94, 1.0, 0.57), tmin_b, tmax_b);
    }
    if (sh == 17u) { // Bed
        return intersect_box(lo, rd, vec3<f32>(0.0, 0.0, 0.0), vec3<f32>(1.0, 0.5625, 1.0), tmin_b, tmax_b);
    }
    if (sh == 19u) { // PressurePlate
        return intersect_box(lo, rd, vec3<f32>(0.06, 0.0, 0.06), vec3<f32>(0.94, 0.125, 0.94), tmin_b, tmax_b);
    }
    if (sh == 33u) { // Button (6x2x4 unpowered / 6x1x4 powered, floor/wall/ceiling!)
        let bface = (shape_bits >> 10u) & 3u;
        let bpow = ((shape_bits >> 12u) & 1u) != 0u;
        let bh = select(0.125, 0.0625, bpow);
        let wide_x = (facing == 0u || facing == 1u);
        if (bface == 1u) {
            if (facing == 0u) { return intersect_box(lo, rd, vec3<f32>(0.3125, 0.375, 1.0 - bh), vec3<f32>(0.6875, 0.625, 1.0), tmin_b, tmax_b); }
            if (facing == 1u) { return intersect_box(lo, rd, vec3<f32>(0.3125, 0.375, 0.0), vec3<f32>(0.6875, 0.625, bh), tmin_b, tmax_b); }
            if (facing == 2u) { return intersect_box(lo, rd, vec3<f32>(1.0 - bh, 0.375, 0.3125), vec3<f32>(1.0, 0.625, 0.6875), tmin_b, tmax_b); }
            return intersect_box(lo, rd, vec3<f32>(0.0, 0.375, 0.3125), vec3<f32>(bh, 0.625, 0.6875), tmin_b, tmax_b);
        }
        let y0 = select(0.0, 1.0 - bh, bface == 2u);
        let y1 = select(bh, 1.0, bface == 2u);
        if (wide_x) {
            return intersect_box(lo, rd, vec3<f32>(0.3125, y0, 0.375), vec3<f32>(0.6875, y1, 0.625), tmin_b, tmax_b);
        }
        return intersect_box(lo, rd, vec3<f32>(0.375, y0, 0.3125), vec3<f32>(0.625, y1, 0.6875), tmin_b, tmax_b);
    }
    if (sh == 20u) { // FenceGate
        if (facing == 0u || facing == 1u) {
            return intersect_box(lo, rd, vec3<f32>(0.0, 0.31, 0.43), vec3<f32>(1.0, 1.0, 0.57), tmin_b, tmax_b);
        }
        return intersect_box(lo, rd, vec3<f32>(0.43, 0.31, 0.0), vec3<f32>(0.57, 1.0, 1.0), tmin_b, tmax_b);
    }
    if (sh == 21u) { // Campfire low crossed log cradle
        return intersect_box(lo, rd, vec3<f32>(0.0, 0.0, 0.0), vec3<f32>(1.0, 0.4375, 1.0), tmin_b, tmax_b);
    }
    if (sh == 22u) { // FlowerPot (+ optional potted plant stem)
        var best = intersect_box(lo, rd, vec3<f32>(0.3125, 0.0, 0.3125), vec3<f32>(0.6875, 0.375, 0.6875), tmin_b, tmax_b);
        if (flag_top) {
            let h2 = intersect_box(lo, rd, vec3<f32>(0.375, 0.375, 0.375), vec3<f32>(0.625, 0.8125, 0.625), tmin_b, tmax_b);
            if (h2.hit && (!best.hit || h2.t < best.t)) { best = h2; }
        }
        return best;
    }
    if (sh == 23u) { // Anvil
        var best = intersect_box(lo, rd, vec3<f32>(0.125, 0.0, 0.125), vec3<f32>(0.875, 0.25, 0.875), tmin_b, tmax_b);
        let h2 = intersect_box(lo, rd, vec3<f32>(0.25, 0.25, 0.25), vec3<f32>(0.75, 0.625, 0.75), tmin_b, tmax_b);
        if (h2.hit && (!best.hit || h2.t < best.t)) { best = h2; }
        var tb0 = vec3<f32>(0.1875, 0.625, 0.0);
        var tb1 = vec3<f32>(0.8125, 1.0, 1.0);
        if (facing == 2u || facing == 3u) { tb0 = vec3<f32>(0.0, 0.625, 0.1875); tb1 = vec3<f32>(1.0, 1.0, 0.8125); }
        let h3 = intersect_box(lo, rd, tb0, tb1, tmin_b, tmax_b);
        if (h3.hit && (!best.hit || h3.t < best.t)) { best = h3; }
        return best;
    }
    if (sh == 24u) { // Grindstone
        return intersect_box(lo, rd, vec3<f32>(0.22, 0.18, 0.22), vec3<f32>(0.78, 0.88, 0.78), tmin_b, tmax_b);
    }
    if (sh == 25u) { // Hopper
        var best = intersect_box(lo, rd, vec3<f32>(0.0, 0.625, 0.0), vec3<f32>(1.0, 1.0, 1.0), tmin_b, tmax_b);
        let h2 = intersect_box(lo, rd, vec3<f32>(0.25, 0.25, 0.25), vec3<f32>(0.75, 0.625, 0.75), tmin_b, tmax_b);
        if (h2.hit && (!best.hit || h2.t < best.t)) { best = h2; }
        let h3 = intersect_box(lo, rd, vec3<f32>(0.375, 0.0, 0.375), vec3<f32>(0.625, 0.25, 0.625), tmin_b, tmax_b);
        if (h3.hit && (!best.hit || h3.t < best.t)) { best = h3; }
        return best;
    }
    if (sh == 26u) { // ChestLike (14/16)
        return intersect_box(lo, rd, vec3<f32>(0.0625, 0.0, 0.0625), vec3<f32>(0.9375, 0.875, 0.9375), tmin_b, tmax_b);
    }
    if (sh == 27u) { // Lectern
        var best = intersect_box(lo, rd, vec3<f32>(0.0, 0.0, 0.0), vec3<f32>(1.0, 0.125, 1.0), tmin_b, tmax_b);
        let h2 = intersect_box(lo, rd, vec3<f32>(0.25, 0.125, 0.25), vec3<f32>(0.75, 0.8125, 0.75), tmin_b, tmax_b);
        if (h2.hit && (!best.hit || h2.t < best.t)) { best = h2; }
        let h3 = intersect_box(lo, rd, vec3<f32>(0.06, 0.75, 0.06), vec3<f32>(0.94, 0.94, 0.94), tmin_b, tmax_b);
        if (h3.hit && (!best.hit || h3.t < best.t)) { best = h3; }
        return best;
    }
    if (sh == 28u) { // Cauldron
        var best = intersect_box(lo, rd, vec3<f32>(0.0, 0.1875, 0.0), vec3<f32>(1.0, 0.3125, 1.0), tmin_b, tmax_b);
        let h1 = intersect_box(lo, rd, vec3<f32>(0.0, 0.0, 0.0), vec3<f32>(1.0, 1.0, 0.125), tmin_b, tmax_b);
        if (h1.hit && (!best.hit || h1.t < best.t)) { best = h1; }
        let h2 = intersect_box(lo, rd, vec3<f32>(0.0, 0.0, 0.875), vec3<f32>(1.0, 1.0, 1.0), tmin_b, tmax_b);
        if (h2.hit && (!best.hit || h2.t < best.t)) { best = h2; }
        let h3 = intersect_box(lo, rd, vec3<f32>(0.0, 0.0, 0.125), vec3<f32>(0.125, 1.0, 0.875), tmin_b, tmax_b);
        if (h3.hit && (!best.hit || h3.t < best.t)) { best = h3; }
        let h4 = intersect_box(lo, rd, vec3<f32>(0.875, 0.0, 0.125), vec3<f32>(1.0, 1.0, 0.875), tmin_b, tmax_b);
        if (h4.hit && (!best.hit || h4.t < best.t)) { best = h4; }
        return best;
    }
    if (sh == 29u) { // Bell
        var best = intersect_box(lo, rd, vec3<f32>(0.25, 0.1875, 0.25), vec3<f32>(0.75, 0.75, 0.75), tmin_b, tmax_b);
        let h2 = intersect_box(lo, rd, vec3<f32>(0.0, 0.8125, 0.4375), vec3<f32>(1.0, 0.9375, 0.5625), tmin_b, tmax_b);
        if (h2.hit && (!best.hit || h2.t < best.t)) { best = h2; }
        return best;
    }
    if (sh == 30u) { // WallTorch
        if (facing == 1u) { return intersect_box(lo, rd, vec3<f32>(0.4375, 0.1875, 0.0625), vec3<f32>(0.5625, 0.8125, 0.25), tmin_b, tmax_b); }
        if (facing == 2u) { return intersect_box(lo, rd, vec3<f32>(0.75, 0.1875, 0.4375), vec3<f32>(0.9375, 0.8125, 0.5625), tmin_b, tmax_b); }
        if (facing == 3u) { return intersect_box(lo, rd, vec3<f32>(0.0625, 0.1875, 0.4375), vec3<f32>(0.25, 0.8125, 0.5625), tmin_b, tmax_b); }
        return intersect_box(lo, rd, vec3<f32>(0.4375, 0.1875, 0.75), vec3<f32>(0.5625, 0.8125, 0.9375), tmin_b, tmax_b);
    }
    if (sh == 31u) { // HangingSign
        if (facing == 0u || facing == 1u) {
            return intersect_box(lo, rd, vec3<f32>(0.0625, 0.0, 0.4375), vec3<f32>(0.9375, 0.625, 0.5625), tmin_b, tmax_b);
        }
        return intersect_box(lo, rd, vec3<f32>(0.4375, 0.0, 0.0625), vec3<f32>(0.5625, 0.625, 0.9375), tmin_b, tmax_b);
    }
    // CrossPlant (12)
    var best = intersect_box(lo, rd, vec3<f32>(0.16, 0.0, 0.46), vec3<f32>(0.84, 1.0, 0.54), tmin_b, tmax_b);
    let h2 = intersect_box(lo, rd, vec3<f32>(0.46, 0.0, 0.16), vec3<f32>(0.54, 1.0, 0.84), tmin_b, tmax_b);
    if (h2.hit && (!best.hit || h2.t < best.t)) { best = h2; }
    return best;
}

// ============================================================================
// PRO v1.0.2: 4-CORNER SLOPED FLUID SURFACE (WATER / LAVA level=0..15)
// ============================================================================

struct FluidHit {
    hit: bool,
    t: f32,
    axis: u32,
    sgn: f32,
    nrm: vec3<f32>,
    is_sloped: bool,
};

fn is_same_fluid_id(bid: u32, is_lava: bool) -> bool {
    if (bid == 0u) { return false; }
    let v = palette[bid];
    let sb = v.tile_b_shape >> 16u;
    if ((sb & 255u) == 32u) {
        let nb_lava = ((sb >> 12u) & 1u) != 0u;
        return nb_lava == is_lava;
    }
    return !is_lava && ((v.flags & 256u) != 0u);
}

fn test_waterlogged_hit(
    ix: i32,
    iy: i32,
    iz: i32,
    prev_id: u32,
    lo: vec3<f32>,
    rd: vec3<f32>,
    t0: f32,
    t1: f32,
) -> SubHit {
    let water_above = is_same_fluid_id(get_block_id(ix, iy + 1, iz), false);
    let wh = select(8.0 / 9.0, 1.0, water_above);
    let prev_w = is_same_fluid_id(prev_id, false);
    let entry_y = lo.y + rd.y * t0;
    if (prev_w && entry_y <= wh + 1e-4) {
        return SubHit(false, 0.0, 1u, 1.0);
    }
    return intersect_box(lo, rd, vec3<f32>(0.0, 0.0, 0.0), vec3<f32>(1.0, wh, 1.0), t0, t1);
}

fn fluid_single_h_gpu(lvl: u32) -> f32 {
    if (lvl >= 8u) { return 1.0; }
    if (lvl == 0u) { return 8.0 / 9.0; }
    return f32(8u - lvl) / 9.0;
}

fn fluid_corner_heights_gpu(ix: i32, iy: i32, iz: i32, is_lava: bool) -> vec4<f32> {
    if (is_same_fluid_id(get_block_id(ix, iy + 1, iz), is_lava)) {
        return vec4<f32>(1.0, 1.0, 1.0, 1.0);
    }
    var out = vec4<f32>(8.0 / 9.0);
    for (var ci = 0u; ci < 4u; ci = ci + 1u) {
        let cx = select(0, 1, ci == 1u || ci == 2u);
        let cz = select(0, 1, ci == 2u || ci == 3u);
        var locked = false;
        var sum = 0.0;
        var weight = 0.0;
        for (var ox = 0; ox < 2; ox = ox + 1) {
            let dx = cx - 1 + ox;
            for (var oz = 0; oz < 2; oz = oz + 1) {
                let dz = cz - 1 + oz;
                if (is_same_fluid_id(get_block_id(ix + dx, iy + 1, iz + dz), is_lava)) {
                    locked = true;
                    break;
                }
                let nid = get_block_id(ix + dx, iy, iz + dz);
                if (is_same_fluid_id(nid, is_lava)) {
                    let sb_n = palette[nid].tile_b_shape >> 16u;
                    let lvl = select(0u, (sb_n >> 8u) & 15u, (sb_n & 255u) == 32u);
                    if (lvl >= 8u) {
                        locked = true;
                        break;
                    }
                    let fh = fluid_single_h_gpu(lvl);
                    if (lvl == 0u) {
                        sum = sum + fh * 10.0;
                        weight = weight + 10.0;
                    } else {
                        sum = sum + fh;
                        weight = weight + 1.0;
                    }
                } else {
                    let is_solid = (nid != 0u) && ((palette[nid].flags & 8u) != 0u);
                    if (!is_solid) {
                        weight = weight + 1.0;
                    }
                }
            }
            if (locked) { break; }
        }
        let h_val = select(select(8.0 / 9.0, clamp(sum / weight, 0.06, 1.0), weight > 0.0), 1.0, locked);
        if (ci == 0u) { out.x = h_val; }
        else if (ci == 1u) { out.y = h_val; }
        else if (ci == 2u) { out.z = h_val; }
        else { out.w = h_val; }
    }
    return out;
}

fn test_fluid_sloped(
    ix: i32,
    iy: i32,
    iz: i32,
    is_lava: bool,
    lo: vec3<f32>,
    rd: vec3<f32>,
    t_min: f32,
    t_max: f32,
    entry_axis: u32,
    entry_sgn: f32,
    skip_entry_side: bool,
) -> FluidHit {
    let h = fluid_corner_heights_gpu(ix, iy, iz, is_lava);
    let h00 = h.x; let h10 = h.y; let h11 = h.z; let h01 = h.w;
    let sloped = (abs(h00 - h10) > 0.01) || (abs(h10 - h11) > 0.01) || (abs(h11 - h01) > 0.01);
    let c0 = h00;
    let cx = h10 - h00;
    let cz = h01 - h00;
    let cxz = h00 - h10 - h01 + h11;

    let ep = lo + rd * t_min;
    let ex = clamp(ep.x, 0.0, 1.0);
    let ez = clamp(ep.z, 0.0, 1.0);
    let surf_e = c0 + cx * ex + cz * ez + cxz * ex * ez;
    if (ep.y <= surf_e + 1e-4) {
        if (skip_entry_side) {
            return FluidHit(false, 0.0, 1u, 1.0, vec3<f32>(0.0, 1.0, 0.0), sloped);
        }
        var enrm = vec3<f32>(0.0, 0.0, entry_sgn);
        if (entry_axis == 1u) {
            if (entry_sgn > 0.0) {
                let dhdx = cx + cxz * ez;
                let dhdz = cz + cxz * ex;
                enrm = normalize(vec3<f32>(-dhdx, 1.0, -dhdz));
            } else {
                enrm = vec3<f32>(0.0, -1.0, 0.0);
            }
        } else if (entry_axis == 0u) {
            enrm = vec3<f32>(entry_sgn, 0.0, 0.0);
        }
        return FluidHit(true, t_min, entry_axis, entry_sgn, enrm, sloped);
    }

    // Solve closed-form quadratic for bilinear sloped top surface
    let qa = cxz * rd.x * rd.z;
    let qb = cx * rd.x + cz * rd.z + cxz * (lo.x * rd.z + lo.z * rd.x) - rd.y;
    let qc = c0 + cx * lo.x + cz * lo.z + cxz * lo.x * lo.z - lo.y;

    var r0 = 1e30;
    var r1 = 1e30;
    var n_roots = 0u;
    if (abs(qa) < 1e-6) {
        if (abs(qb) > 1e-7) {
            r0 = -qc / qb;
            n_roots = 1u;
        }
    } else {
        let disc = qb * qb - 4.0 * qa * qc;
        if (disc >= 0.0) {
            let sd = sqrt(disc);
            let inv2a = 0.5 / qa;
            let t_a = (-qb - sd) * inv2a;
            let t_b = (-qb + sd) * inv2a;
            r0 = min(t_a, t_b);
            r1 = max(t_a, t_b);
            n_roots = 2u;
        }
    }
    for (var ri = 0u; ri < n_roots; ri = ri + 1u) {
        let tc = select(r1, r0, ri == 0u);
        if (tc >= t_min - 1e-4 && tc <= t_max + 1e-4) {
            let hx = lo.x + rd.x * tc;
            let hz = lo.z + rd.z * tc;
            if (hx >= -1e-3 && hx <= 1.001 && hz >= -1e-3 && hz <= 1.001) {
                let cx_c = clamp(hx, 0.0, 1.0);
                let cz_c = clamp(hz, 0.0, 1.0);
                let dhdx = cx + cxz * cz_c;
                let dhdz = cz + cxz * cx_c;
                let fnrm = normalize(vec3<f32>(-dhdx, 1.0, -dhdz));
                return FluidHit(true, max(tc, t_min), 1u, 1.0, fnrm, sloped);
            }
        }
    }
    return FluidHit(false, 0.0, 1u, 1.0, vec3<f32>(0.0, 1.0, 0.0), sloped);
}

struct CustomHit {
    hit: bool,
    t: f32,
    axis: u32,
    sgn: f32,
    nrm: vec3<f32>,
    tex: vec4<f32>,
    tint: u32,
};

fn cm_face_from_axis_sign(axis: u32, sgn: f32) -> u32 {
    if (axis == 1u) { return select(1u, 0u, sgn > 0.0); }
    if (axis == 0u) { return select(3u, 2u, sgn > 0.0); }
    return select(5u, 4u, sgn > 0.0);
}

fn cm_face_normal(fidx: u32) -> vec3<f32> {
    if (fidx == 0u) { return vec3<f32>(0.0, 1.0, 0.0); }
    if (fidx == 1u) { return vec3<f32>(0.0, -1.0, 0.0); }
    if (fidx == 2u) { return vec3<f32>(1.0, 0.0, 0.0); }
    if (fidx == 3u) { return vec3<f32>(-1.0, 0.0, 0.0); }
    if (fidx == 4u) { return vec3<f32>(0.0, 0.0, 1.0); }
    return vec3<f32>(0.0, 0.0, -1.0);
}

fn cm_get_face_meta(bi: u32, fidx: u32) -> u32 {
    switch (fidx) {
        case 0u: { return custom_boxes[bi].face_meta0.x; }
        case 1u: { return custom_boxes[bi].face_meta0.y; }
        case 2u: { return custom_boxes[bi].face_meta0.z; }
        case 3u: { return custom_boxes[bi].face_meta0.w; }
        case 4u: { return custom_boxes[bi].face_meta1.x; }
        default: { return custom_boxes[bi].face_meta1.y; }
    }
}

fn cm_get_face_uv(bi: u32, fidx: u32) -> vec4<f32> {
    switch (fidx) {
        case 0u: { return custom_boxes[bi].face_uv[0]; }
        case 1u: { return custom_boxes[bi].face_uv[1]; }
        case 2u: { return custom_boxes[bi].face_uv[2]; }
        case 3u: { return custom_boxes[bi].face_uv[3]; }
        case 4u: { return custom_boxes[bi].face_uv[4]; }
        default: { return custom_boxes[bi].face_uv[5]; }
    }
}

fn cm_safe_frac(num: f32, den: f32) -> f32 {
    if (abs(den) < 1e-4) { return 0.5; }
    return clamp(num / den, 0.0, 1.0);
}

fn cm_local_st(fidx: u32, hp: vec3<f32>, b0: vec3<f32>, b1: vec3<f32>) -> vec2<f32> {
    let d = b1 - b0;
    var s = 0.0;
    var t = 0.0;
    if (fidx == 0u) {
        s = cm_safe_frac(hp.x - b0.x, d.x); t = cm_safe_frac(hp.z - b0.z, d.z);
    } else if (fidx == 1u) {
        s = cm_safe_frac(hp.x - b0.x, d.x); t = cm_safe_frac(b1.z - hp.z, d.z);
    } else if (fidx == 2u) {
        s = cm_safe_frac(b1.z - hp.z, d.z); t = cm_safe_frac(b1.y - hp.y, d.y);
    } else if (fidx == 3u) {
        s = cm_safe_frac(hp.z - b0.z, d.z); t = cm_safe_frac(b1.y - hp.y, d.y);
    } else if (fidx == 4u) {
        s = cm_safe_frac(hp.x - b0.x, d.x); t = cm_safe_frac(b1.y - hp.y, d.y);
    } else {
        s = cm_safe_frac(b1.x - hp.x, d.x); t = cm_safe_frac(b1.y - hp.y, d.y);
    }
    return clamp(vec2<f32>(s, t), vec2<f32>(0.0), vec2<f32>(1.0));
}

fn cm_box_face_normal(fidx: u32, b0: vec3<f32>, b1: vec3<f32>) -> vec3<f32> {
    let sx = select(1.0, -1.0, b1.x < b0.x);
    let sy = select(1.0, -1.0, b1.y < b0.y);
    let sz = select(1.0, -1.0, b1.z < b0.z);
    var flip = sx * sy;
    if (fidx == 0u || fidx == 1u) { flip = sx * sz; }
    else if (fidx == 2u || fidx == 3u) { flip = sy * sz; }
    return cm_face_normal(fidx) * flip;
}

fn cm_map_uv(uv_rect: vec4<f32>, uv_rot: u32, st: vec2<f32>) -> vec2<f32> {
    var sr = st.x;
    var tr = st.y;
    if (uv_rot == 1u) { sr = st.y; tr = 1.0 - st.x; }
    else if (uv_rot == 2u) { sr = 1.0 - st.x; tr = 1.0 - st.y; }
    else if (uv_rot == 3u) { sr = 1.0 - st.y; tr = st.x; }
    return vec2<f32>(
        uv_rect.x + (uv_rect.z - uv_rect.x) * sr,
        uv_rect.y + (uv_rect.w - uv_rect.y) * tr
    );
}

fn cm_shade_from_normal(n: vec3<f32>) -> f32 {
    let sx = select(0.78, 0.86, n.x >= 0.0);
    let sy = select(0.58, 1.00, n.y >= 0.0);
    let sz = select(0.72, 0.90, n.z >= 0.0);
    let n2 = n * n;
    return (sx * n2.x + sy * n2.y + sz * n2.z) / max(n2.x + n2.y + n2.z, 1e-5);
}

fn test_custom_model(offset: u32, count: u32, lo: vec3<f32>, rd: vec3<f32>, tmin_b: f32, tmax_b: f32) -> CustomHit {
    var best = CustomHit(false, tmax_b, 1u, 1.0, vec3<f32>(0.0, 1.0, 0.0), vec4<f32>(0.0), 0u);
    let max_b = arrayLength(&custom_boxes);
    let end_i = min(offset + count, max_b);

    for (var bi = offset; bi < end_i; bi = bi + 1u) {
        let bmin_r = custom_boxes[bi].bmin_rot;
        let bmax_p = custom_boxes[bi].bmax_pad;
        let b0 = bmin_r.xyz;
        let b1 = bmax_p.xyz;
        let has_rot = bmin_r.w > 0.5;
        let r0 = custom_boxes[bi].rot_r0_tx;
        let r1 = custom_boxes[bi].rot_r1_ty;
        let r2 = custom_boxes[bi].rot_r2_tz;

        var ro_l = lo;
        var rd_l = rd;
        if (has_rot) {
            let dl = lo - vec3<f32>(r0.w, r1.w, r2.w);
            ro_l = r0.xyz * dl.x + r1.xyz * dl.y + r2.xyz * dl.z;
            rd_l = r0.xyz * rd.x + r1.xyz * rd.y + r2.xyz * rd.z;
        }

        let lo_b = min(b0, b1);
        let hi_b = max(b0, b1);
        let axis_flip = vec3<f32>(
            select(1.0, -1.0, b0.x > b1.x),
            select(1.0, -1.0, b0.y > b1.y),
            select(1.0, -1.0, b0.z > b1.z),
        );
        let inverted = (axis_flip.x * axis_flip.y * axis_flip.z) < 0.0;
        let thin = (hi_b - lo_b) < vec3<f32>(0.004);
        let p0 = select(lo_b, lo_b - vec3<f32>(0.002), thin);
        let p1 = select(hi_b, hi_b + vec3<f32>(0.002), thin);

        var t_en = -1e30;
        var t_ex = 1e30;
        var en_ax = 1u;
        var en_sg = 1.0;
        var ex_ax = 1u;
        var ex_sg = -1.0;
        var hit = true;

        for (var a = 0u; a < 3u; a = a + 1u) {
            let rv = rd_l[a];
            let ov = ro_l[a];
            if (abs(rv) < 1e-7) {
                if (ov < p0[a] || ov > p1[a]) { hit = false; break; }
            } else {
                let inv = 1.0 / rv;
                var t0 = (p0[a] - ov) * inv;
                var t1 = (p1[a] - ov) * inv;
                var sg0 = -1.0;
                var sg1 = 1.0;
                if (t0 > t1) {
                    let tt = t0; t0 = t1; t1 = tt;
                    sg0 = 1.0; sg1 = -1.0;
                }
                if (t0 > t_en) { t_en = t0; en_ax = a; en_sg = sg0; }
                if (t1 < t_ex) { t_ex = t1; ex_ax = a; ex_sg = sg1; }
                if (t_en > t_ex) { hit = false; break; }
            }
        }
        if (!hit || t_ex < tmin_b - 1e-3 || t_en >= best.t) { continue; }

        let min_en = max(tmin_b - 0.5, 0.0);
        let min_ex = max(tmin_b - 1e-3, 0.0);
        for (var side_pass = 0u; side_pass < 2u; side_pass = side_pass + 1u) {
            if (inverted && side_pass == 0u) { continue; }
            let tc = select(t_ex, t_en, side_pass == 0u);
            let min_ok = select(min_ex, min_en, side_pass == 0u);
            if (tc < min_ok || tc >= best.t) { continue; }
            let ax = select(ex_ax, en_ax, side_pass == 0u);
            let sg = select(ex_sg, en_sg, side_pass == 0u);
            let fsg = sg * axis_flip[ax];
            let fidx = cm_face_from_axis_sign(ax, fsg);
            let fm = cm_get_face_meta(bi, fidx);
            if (((fm >> 18u) & 1u) == 0u) { continue; }
            let tile = fm & 0xFFFFu;
            let uv_rot = (fm >> 16u) & 3u;
            let f_tint = (fm >> 19u) & 1u;
            let uv_rect = cm_get_face_uv(bi, fidx);
            let hp_l = ro_l + rd_l * tc;
            let st = cm_local_st(fidx, hp_l, b0, b1);
            let uv = cm_map_uv(uv_rect, uv_rot, st);
            let tex = sample_atlas(tile, uv.x, uv.y);
            if (tex.a < 0.08) { continue; }

            var n_l = cm_box_face_normal(fidx, b0, b1);
            if (side_pass == 1u && !inverted) { n_l = -n_l; }
            var n_w = n_l;
            if (has_rot) {
                n_w = vec3<f32>(dot(r0.xyz, n_l), dot(r1.xyz, n_l), dot(r2.xyz, n_l));
            }
            let an = abs(n_w);
            var dom_ax = 2u;
            var dom_sg = select(-1.0, 1.0, n_w.z >= 0.0);
            if (an.y >= an.x && an.y >= an.z) {
                dom_ax = 1u; dom_sg = select(-1.0, 1.0, n_w.y >= 0.0);
            } else if (an.x >= an.z) {
                dom_ax = 0u; dom_sg = select(-1.0, 1.0, n_w.x >= 0.0);
            }
            best = CustomHit(true, tc, dom_ax, dom_sg, n_w, tex, f_tint);
            break;
        }
    }
    return best;
}

// ============================================================================
// PRO CINEMATIC RENDER STUDIO FUNCTIONS
// (Volumetric God Rays · Soft Shadows · Water Ripples & Reflections · Warm GI · 2x SSAA · ACES)
// ============================================================================
fn srgb_to_lin(c: vec3<f32>) -> vec3<f32> {
    return pow(max(c, vec3<f32>(0.0)), vec3<f32>(2.2));
}

fn lin_to_srgb(c: vec3<f32>) -> vec3<f32> {
    return pow(clamp(c, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(1.0 / 2.2));
}

fn aces_filmic(x: vec3<f32>) -> vec3<f32> {
    let a = 2.51;
    let b = 0.03;
    let c = 2.43;
    let d = 0.59;
    let e = 0.14;
    return clamp((x * (a * x + vec3<f32>(b))) / (x * (c * x + vec3<f32>(d)) + vec3<f32>(e)), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn ign(px: u32, py: u32, salt: u32) -> f32 {
    let v = vec2<f32>(f32(px) + f32(salt) * 5.588238, f32(py) + f32(salt) * 7.231416);
    return fract(52.9829189 * fract(dot(v, vec2<f32>(0.06711056, 0.00583715))));
}

fn make_tangent_basis(n: vec3<f32>) -> mat2x3<f32> {
    let up_ref = select(vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(1.0, 0.0, 0.0), abs(n.y) > 0.92);
    let t = normalize(cross(up_ref, n));
    let b = cross(n, t);
    return mat2x3<f32>(t, b);
}

struct SkyLightRig {
    zenith: vec3<f32>,
    horizon: vec3<f32>,
    sun_col: vec3<f32>,
    beam_col: vec3<f32>,
    mist_col: vec3<f32>,
    sun_strength: f32,
    sky_ambient: f32,
    light_boost: f32,
};

fn eval_sky_rig(mode: i32, sun_y: f32) -> SkyLightRig {
    let day_r = SkyLightRig(
        vec3<f32>(0.10, 0.34, 0.88),
        vec3<f32>(0.62, 0.78, 0.96),
        vec3<f32>(1.10, 0.98, 0.82),
        vec3<f32>(1.18, 0.96, 0.70),
        vec3<f32>(0.55, 0.70, 0.90),
        2.15, 0.36, 0.95
    );
    let sun_r = SkyLightRig(
        vec3<f32>(0.07, 0.11, 0.34),
        vec3<f32>(1.05, 0.42, 0.20),
        vec3<f32>(1.25, 0.62, 0.28),
        vec3<f32>(1.35, 0.68, 0.30),
        vec3<f32>(0.78, 0.44, 0.32),
        1.55, 0.42, 1.70
    );
    let twi_r = SkyLightRig(
        vec3<f32>(0.015, 0.025, 0.09),
        vec3<f32>(0.14, 0.10, 0.26),
        vec3<f32>(0.42, 0.48, 0.78),
        vec3<f32>(0.48, 0.44, 0.72),
        vec3<f32>(0.12, 0.12, 0.24),
        0.52, 0.22, 2.35
    );
    let nit_r = SkyLightRig(
        vec3<f32>(0.010, 0.020, 0.058),
        vec3<f32>(0.036, 0.060, 0.135),
        vec3<f32>(0.42, 0.56, 0.88),
        vec3<f32>(0.34, 0.46, 0.78),
        vec3<f32>(0.04, 0.065, 0.14),
        0.62, 0.25, 2.95
    );
    if (mode == 1) { return sun_r; }
    if (mode == 2) { return twi_r; }
    if (mode == 3) { return nit_r; }
    if (mode == 4) {
        // Continuous solar-elevation cycle for 60fps Orbit Time-of-Day sweep!
        if (sun_y >= 0.42) {
            return day_r;
        } else if (sun_y >= 0.12) {
            let t = clamp((sun_y - 0.12) / 0.30, 0.0, 1.0);
            return SkyLightRig(
                mix(sun_r.zenith, day_r.zenith, t),
                mix(sun_r.horizon, day_r.horizon, t),
                mix(sun_r.sun_col, day_r.sun_col, t),
                mix(sun_r.beam_col, day_r.beam_col, t),
                mix(sun_r.mist_col, day_r.mist_col, t),
                mix(sun_r.sun_strength, day_r.sun_strength, t),
                mix(sun_r.sky_ambient, day_r.sky_ambient, t),
                mix(sun_r.light_boost, day_r.light_boost, t),
            );
        } else if (sun_y >= -0.06) {
            let t = clamp((sun_y + 0.06) / 0.18, 0.0, 1.0);
            return SkyLightRig(
                mix(twi_r.zenith, sun_r.zenith, t),
                mix(twi_r.horizon, sun_r.horizon, t),
                mix(twi_r.sun_col, sun_r.sun_col, t),
                mix(twi_r.beam_col, sun_r.beam_col, t),
                mix(twi_r.mist_col, sun_r.mist_col, t),
                mix(twi_r.sun_strength, sun_r.sun_strength, t),
                mix(twi_r.sky_ambient, sun_r.sky_ambient, t),
                mix(twi_r.light_boost, sun_r.light_boost, t),
            );
        } else {
            let t = clamp((sun_y + 0.28) / 0.22, 0.0, 1.0);
            return SkyLightRig(
                mix(nit_r.zenith, twi_r.zenith, t),
                mix(nit_r.horizon, twi_r.horizon, t),
                mix(nit_r.sun_col, twi_r.sun_col, t),
                mix(nit_r.beam_col, twi_r.beam_col, t),
                mix(nit_r.mist_col, twi_r.mist_col, t),
                mix(nit_r.sun_strength, twi_r.sun_strength, t),
                mix(nit_r.sky_ambient, twi_r.sky_ambient, t),
                mix(nit_r.light_boost, twi_r.light_boost, t),
            );
        }
    }
    return day_r;
}

fn sky_hash21(p: vec2<f32>) -> f32 {
    let p2 = fract(p * vec2<f32>(123.34, 456.21));
    let p3 = p2 + dot(p2, p2 + 45.32);
    return fract(p3.x * p3.y);
}

fn sky_vnoise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = sky_hash21(i);
    let b = sky_hash21(i + vec2<f32>(1.0, 0.0));
    let c = sky_hash21(i + vec2<f32>(0.0, 1.0));
    let d = sky_hash21(i + vec2<f32>(1.0, 1.0));
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

fn sky_fbm4(p_in: vec2<f32>) -> f32 {
    var p = p_in;
    var acc = 0.0;
    var amp = 0.52;
    let rot = mat2x2<f32>(0.80, -0.60, 0.60, 0.80);
    for (var k = 0u; k < 4u; k = k + 1u) {
        acc = acc + amp * sky_vnoise(p);
        p = rot * p * 2.04 + vec2<f32>(7.1, 13.7);
        amp = amp * 0.48;
    }
    return acc;
}

fn cinematic_sky_lin(rd: vec3<f32>, sun: vec3<f32>, rig: SkyLightRig, mode: i32) -> vec3<f32> {
    let dy = max(rd.y, 0.0);
    let grad = pow(dy, 0.52);
    var col = mix(rig.horizon, rig.zenith, grad);
    // Warm horizon atmospheric scatter band near the sun azimuth
    let sd = max(dot(rd, sun), 0.0);
    let h_band = exp(-abs(rd.y) * 5.2);
    col = col + rig.beam_col * (pow(sd, 6.0) * 0.34 * h_band);
    // Mie sun aureole + crisp solar disc
    col = col + rig.sun_col * (pow(sd, 48.0) * 0.58);
    if (sd > 0.9965) {
        let disc = smoothstep(0.9965, 0.9994, sd);
        col = col + rig.sun_col * (disc * 4.2);
    }
    // 2-Layer Domain-Warped fBM Volumetric-Style Clouds (Cumulus Deck + High Cirrus Wisps)
    var cloud_cover = 0.0;
    if (rd.y > 0.025) {
        let drift = vec2<f32>(U.studio0.z * 0.014, U.studio0.z * 0.007);
        let horiz_fade = smoothstep(0.025, 0.22, rd.y);
        let is_night = (mode == 3) || (mode == 4 && sun.y < -0.08);
        let night_atten = select(1.0, 0.42, is_night);

        // Layer 1: Sculpted cumulus cloud deck with directional sun silver-lining & under-lit sunset bellies
        let cu = rd.xz / (rd.y + 0.16) * 0.82 + drift;
        let warp = vec2<f32>(sky_fbm4(cu * 0.65 + vec2<f32>(3.1, 1.7)), sky_fbm4(cu * 0.65 + vec2<f32>(8.4, 5.2)));
        let dens = sky_fbm4(cu + (warp - vec2<f32>(0.5)) * 0.85);
        let sun_step = sun.xz / max(abs(sun.y) + 0.35, 0.35) * 0.14;
        let dens_sun = sky_fbm4(cu + sun_step + (warp - vec2<f32>(0.5)) * 0.85);
        let cum_mask = smoothstep(0.47, 0.78, dens) * horiz_fade;
        let lit_edge = clamp((dens - dens_sun) * 3.4 + 0.52, 0.0, 1.0);
        let silver_lining = pow(sd, 5.0) * (1.0 - cum_mask * 0.45) * 0.85;
        let cloud_dark = mix(rig.zenith * 0.78, rig.horizon * 0.96, 0.55);
        let cloud_lit = mix(rig.horizon * 1.18, rig.sun_col * 1.28, 0.48 + pow(sd, 2.5) * 0.45);
        let cum_col = mix(cloud_dark, cloud_lit, lit_edge) + rig.beam_col * silver_lining;
        let cum_alpha = cum_mask * 0.62 * night_atten;
        col = mix(col, cum_col, cum_alpha);
        cloud_cover = cum_alpha;

        // Layer 2: High-altitude silky cirrus wisps catching warm dusk/dawn glow
        let ci = rd.xz / (rd.y + 0.08) * 1.95 + drift * 1.85;
        let cirrus_raw = sky_fbm4(vec2<f32>(ci.x * 1.45, ci.y * 0.58) + warp * 0.45);
        let cirrus_mask = smoothstep(0.56, 0.84, cirrus_raw) * smoothstep(0.05, 0.28, rd.y);
        let cirrus_col = mix(rig.horizon * 1.15, rig.beam_col * 1.35, 0.40 + pow(sd, 3.0) * 0.55);
        let cirrus_alpha = cirrus_mask * 0.26 * night_atten;
        col = mix(col, cirrus_col, cirrus_alpha);
        cloud_cover = clamp(cloud_cover + cirrus_alpha * 0.6, 0.0, 0.95);
    }
    // Delicate pinpoint starfield in twilight / night skies (masked softly by clouds, zero blocky squares!)
    if ((mode == 2 || mode == 3 || (mode == 4 && sun.y < 0.02)) && rd.y > 0.06) {
        let sp = rd * 360.0;
        let sc = floor(sp);
        let sf = fract(sp) - vec3<f32>(0.5);
        let sh = fract(sin(dot(sc, vec3<f32>(12.9898, 78.233, 37.719))) * 43758.5453);
        if (sh > 0.9968) {
            let d2 = dot(sf, sf);
            let pt = smoothstep(0.16, 0.0, d2);
            let night_w = select(0.55, 1.0, mode == 3 || sun.y < -0.10);
            let twinkle = 0.75 + 0.25 * sin(sh * 900.0 + U.studio0.z * 2.4);
            let star_tint = mix(vec3<f32>(0.82, 0.90, 1.0), vec3<f32>(1.0, 0.93, 0.80), fract(sh * 137.0));
            let clear_sky = 1.0 - cloud_cover * 0.85;
            col = col + star_tint * (pt * 2.2 * night_w * twinkle * clear_sky);
        }
    }
    return col;
}

/// Fast DDA shadow transmittance ray (0.0 = solid shadow, 0.55 = dappled foliage, 1.0 = full sun).
fn trace_shadow_trans(o: vec3<f32>, dir: vec3<f32>, max_d: f32) -> f32 {
    var ix = i32(floor(o.x));
    var iy = i32(floor(o.y));
    var iz = i32(floor(o.z));
    let sx = select(-1, 1, dir.x >= 0.0);
    let sy = select(-1, 1, dir.y >= 0.0);
    let sz = select(-1, 1, dir.z >= 0.0);
    let tdx = select(1e9, abs(1.0 / dir.x), abs(dir.x) > 1e-6);
    let tdy = select(1e9, abs(1.0 / dir.y), abs(dir.y) > 1e-6);
    let tdz = select(1e9, abs(1.0 / dir.z), abs(dir.z) > 1e-6);
    var tmx = select((o.x - f32(ix)) * tdx, (f32(ix + 1) - o.x) * tdx, dir.x > 0.0);
    var tmy = select((o.y - f32(iy)) * tdy, (f32(iy + 1) - o.y) * tdy, dir.y > 0.0);
    var tmz = select((o.z - f32(iz)) * tdz, (f32(iz + 1) - o.z) * tdz, dir.z > 0.0);

    var dist = 0.0;
    var trans = 1.0;
    for (var i = 0u; i < 112u; i = i + 1u) {
        if (dist > max_d || trans < 0.06) { break; }
        if (tmx < tmy && tmx < tmz) {
            dist = tmx; ix = ix + sx; tmx = tmx + tdx;
        } else if (tmy < tmz) {
            dist = tmy; iy = iy + sy; tmy = tmy + tdy;
        } else {
            dist = tmz; iz = iz + sz; tmz = tmz + tdz;
        }
        if (iy > i32(U.bmax.w)) { break; }
        let cx = div_floor16(ix);
        let sy_c = div_floor16(iy);
        let cz = div_floor16(iz);
        let pool = lookup_section(cx, sy_c, cz);
        if (pool == 0xFFFFFFFFu) {
            // Fast 16-block empty-section jump in shadow ray!
            let tx16 = next_cell16_t(o.x, dir.x, cx);
            let ty16 = next_cell16_t(o.y, dir.y, sy_c);
            let tz16 = next_cell16_t(o.z, dir.z, cz);
            let jt = min(tx16, min(ty16, tz16));
            if (jt > dist + 1e-3) {
                dist = jt + 1e-3;
                if (dist > max_d) { break; }
                let np = o + dir * dist;
                ix = i32(floor(np.x));
                iy = i32(floor(np.y));
                iz = i32(floor(np.z));
                tmx = select((o.x - f32(ix)) * tdx, (f32(ix + 1) - o.x) * tdx, dir.x > 0.0);
                tmy = select((o.y - f32(iy)) * tdy, (f32(iy + 1) - o.y) * tdy, dir.y > 0.0);
                tmz = select((o.z - f32(iz)) * tdz, (f32(iz + 1) - o.z) * tdz, dir.z > 0.0);
            }
            continue;
        }
        let id = read_block_in_sec(pool, mod16(ix), mod16(iy), mod16(iz));
        if (id != 0u) {
            let v = palette[id];
            let sh_id = (v.tile_b_shape >> 16u) & 255u;
            let is_water = (v.flags & 4u) != 0u;
            if ((v.flags & 8u) != 0u || (v.flags & 128u) != 0u || sh_id == 1u || sh_id == 2u || sh_id == 3u) {
                return 0.0;
            }
            if (!is_water && sh_id == 0u) {
                // Dappled partial shadow through leaves, grates & stained glass!
                trans = trans * 0.58;
            }
        }
    }
    return trans;
}

/// 4-sample Vogel-disk soft penumbra sun shadow!
fn trace_soft_shadow(o: vec3<f32>, sun: vec3<f32>, px: u32, py: u32, salt: u32, softness: f32) -> f32 {
    if (softness < 0.002) {
        return trace_shadow_trans(o, sun, 120.0);
    }
    let basis = make_tangent_basis(sun);
    let rot = ign(px, py, salt + 3u) * 6.2831853;
    var acc = 0.0;
    for (var k = 0u; k < 4u; k = k + 1u) {
        let r = sqrt((f32(k) + 0.5) * 0.25) * softness;
        let ang = rot + f32(k) * 2.3999632;
        let sdir = normalize(sun + (basis[0] * cos(ang) + basis[1] * sin(ang)) * r);
        acc = acc + trace_shadow_trans(o, sdir, 120.0);
    }
    return acc * 0.25;
}

/// Analytic multi-octave animated water wave normal perturbation!
fn water_wave_normal(p: vec3<f32>, time_s: f32) -> vec3<f32> {
    let t = time_s * 1.75;
    let p1 = p.x * 1.55 + p.z * 0.95 + t * 1.15;
    let p2 = -p.x * 1.15 + p.z * 1.85 + t * 1.50;
    let p3 = p.x * 3.10 - p.z * 2.35 - t * 2.20;
    let p4 = p.x * 5.20 + p.z * 4.50 + t * 2.95;
    let dhx = cos(p1) * 0.042 - cos(p2) * 0.032 + cos(p3) * 0.020 + cos(p4) * 0.010;
    let dhz = cos(p1) * 0.026 + cos(p2) * 0.046 - cos(p3) * 0.016 + cos(p4) * 0.009;
    return normalize(vec3<f32>(-dhx, 1.0, -dhz));
}

/// Unpack palette RGB (0x00RRGGBB) into linear HDR vec3<f32>
fn palette_rgb_lin(packed: u32) -> vec3<f32> {
    let s = vec3<f32>(
        f32((packed >> 16u) & 255u) / 255.0,
        f32((packed >> 8u) & 255u) / 255.0,
        f32(packed & 255u) / 255.0,
    );
    return srgb_to_lin(s);
}

/// Fast raytraced point-light gather with true voxel DDA occlusion (no light bleed through walls!).
fn gather_point_lights_cinematic(hp: vec3<f32>, nrm: vec3<f32>, rig: SkyLightRig) -> vec3<f32> {
    let n_lights = u32(clamp(U.bmin.w, 0.0, 64.0));
    if (n_lights == 0u) { return vec3<f32>(0.0); }
    var acc = vec3<f32>(0.0);
    let sp = hp + nrm * 0.14;
    for (var i = 0u; i < n_lights; i = i + 1u) {
        let lp = U.lights_pos[i];
        let lc = U.lights_col[i];
        let rad = lp.w * 1.38;
        let lv = lp.xyz - sp;
        let d2 = dot(lv, lv);
        if (d2 >= rad * rad) { continue; }
        let d = max(sqrt(d2), 0.18);
        let ld = lv / d;
        let ndotl = max(dot(nrm, ld), 0.14);
        var occ = 1.0;
        if (d > 1.35) {
            occ = trace_shadow_trans(sp, ld, d - 0.85);
            occ = 0.08 + 0.92 * occ;
        }
        let u_att = 1.0 - d / rad;
        let att = (u_att * u_att) / (1.0 + 0.085 * d2);
        let warm_lc = srgb_to_lin(lc.rgb) * vec3<f32>(1.18, 1.02, 0.86);
        acc = acc + warm_lc * (lc.w * att * ndotl * occ * rig.light_boost);
    }
    return min(acc, vec3<f32>(2.4));
}

/// Raytraced secondary reflection ray for rippling water surfaces (reflects buildings, lanterns & sky!).
fn trace_reflection_ray(ro: vec3<f32>, rd: vec3<f32>, sun: vec3<f32>, rig: SkyLightRig, mode: i32) -> vec3<f32> {
    let sky_c = cinematic_sky_lin(rd, sun, rig, mode);
    var ix = i32(floor(ro.x));
    var iy = i32(floor(ro.y));
    var iz = i32(floor(ro.z));
    let sx = select(-1, 1, rd.x >= 0.0);
    let sy = select(-1, 1, rd.y >= 0.0);
    let sz = select(-1, 1, rd.z >= 0.0);
    let tdx = select(1e9, abs(1.0 / rd.x), abs(rd.x) > 1e-6);
    let tdy = select(1e9, abs(1.0 / rd.y), abs(rd.y) > 1e-6);
    let tdz = select(1e9, abs(1.0 / rd.z), abs(rd.z) > 1e-6);
    var tmx = select((ro.x - f32(ix)) * tdx, (f32(ix + 1) - ro.x) * tdx, rd.x > 0.0);
    var tmy = select((ro.y - f32(iy)) * tdy, (f32(iy + 1) - ro.y) * tdy, rd.y > 0.0);
    var tmz = select((ro.z - f32(iz)) * tdz, (f32(iz + 1) - ro.z) * tdz, rd.z > 0.0);

    var dist = 0.0;
    var last_ax = 1u;
    let max_d = 128.0;
    for (var it = 0u; it < 200u; it = it + 1u) {
        if (dist > max_d) { break; }
        let cx = div_floor16(ix);
        let sy_c = div_floor16(iy);
        let cz = div_floor16(iz);
        let pool = lookup_section(cx, sy_c, cz);
        if (pool == 0xFFFFFFFFu) {
            let tx16 = next_cell16_t(ro.x, rd.x, cx);
            let ty16 = next_cell16_t(ro.y, rd.y, sy_c);
            let tz16 = next_cell16_t(ro.z, rd.z, cz);
            let jt = min(tx16, min(ty16, tz16));
            if (jt <= dist + 1e-3) {
                dist = dist + 0.05;
            } else {
                if (tx16 <= ty16 && tx16 <= tz16) { last_ax = 0u; }
                else if (ty16 <= tz16) { last_ax = 1u; }
                else { last_ax = 2u; }
                dist = jt + 1e-3;
            }
            if (dist > max_d) { break; }
            let np = ro + rd * dist;
            if (np.x < U.bmin.x || np.x > U.bmax.x || np.y < U.bmin.y || np.y > U.bmax.y || np.z < U.bmin.z || np.z > U.bmax.z) {
                break;
            }
            ix = i32(floor(np.x));
            iy = i32(floor(np.y));
            iz = i32(floor(np.z));
            tmx = select((ro.x - f32(ix)) * tdx, (f32(ix + 1) - ro.x) * tdx, rd.x > 0.0);
            tmy = select((ro.y - f32(iy)) * tdy, (f32(iy + 1) - ro.y) * tdy, rd.y > 0.0);
            tmz = select((ro.z - f32(iz)) * tdz, (f32(iz + 1) - ro.z) * tdz, rd.z > 0.0);
            continue;
        }
        let id = select(0u, read_block_in_sec(pool, mod16(ix), mod16(iy), mod16(iz)), iy <= i32(U.bmax.w));
        if (id != 0u) {
            let vis = palette[id];
            if ((vis.flags & 4u) == 0u) {
                let hp = ro + rd * dist;
                let fu = clamp(hp - vec3<f32>(f32(ix), f32(iy), f32(iz)), vec3<f32>(0.0), vec3<f32>(0.9999));
                var sg = -f32(sz);
                var tile = vis.tiles_ts >> 16u;
                var uv = vec2<f32>(fu.x, 1.0 - fu.y);
                var nrm = vec3<f32>(0.0, 0.0, sg);
                if (last_ax == 1u) {
                    sg = -f32(sy);
                    tile = select(vis.tile_b_shape & 0xFFFFu, vis.tiles_ts & 0xFFFFu, sg > 0.0);
                    uv = vec2<f32>(fu.x, fu.z);
                    nrm = vec3<f32>(0.0, sg, 0.0);
                } else if (last_ax == 0u) {
                    sg = -f32(sx);
                    uv = vec2<f32>(fu.z, 1.0 - fu.y);
                    nrm = vec3<f32>(sg, 0.0, 0.0);
                }
                let tex = sample_atlas(tile, uv.x, uv.y);
                if (tex.a >= 0.08) {
                    let base_lin = srgb_to_lin(apply_camera_tint(tex.rgb, vis.flags, last_ax, sg));
                    var hit_col = base_lin * 2.6;
                    if ((vis.flags & 2u) == 0u) {
                        let ndl = max(dot(nrm, sun), 0.0);
                        let sv = select(0.0, trace_shadow_trans(hp + nrm * 0.06, sun, 72.0), ndl > 0.02);
                        let hemi = mix(rig.horizon * 0.45, rig.zenith * 0.85 + rig.horizon * 0.35, nrm.y * 0.5 + 0.5);
                        hit_col = base_lin * (rig.sun_col * (ndl * sv * rig.sun_strength) + hemi * rig.sky_ambient);
                    }
                    let fade = clamp(dist / max_d, 0.0, 1.0);
                    return mix(hit_col, sky_c, fade * fade * 0.65);
                }
            }
        }
        if (tmx < tmy && tmx < tmz) {
            dist = tmx; ix = ix + sx; tmx = tmx + tdx; last_ax = 0u;
        } else if (tmy < tmz) {
            dist = tmy; iy = iy + sy; tmy = tmy + tdy; last_ax = 1u;
        } else {
            dist = tmz; iz = iz + sz; tmz = tmz + tdz; last_ax = 2u;
        }
    }
    return sky_c;
}

/// 4-Ray Cosine-Weighted Hemisphere Global Illumination (Sky Dome + Emissive Spill + Warm Sunlit Bounce!).
fn trace_gi_irradiance(
    hp: vec3<f32>,
    nrm: vec3<f32>,
    sun: vec3<f32>,
    rig: SkyLightRig,
    mode: i32,
    px: u32,
    py: u32,
    salt: u32,
) -> vec3<f32> {
    let basis = make_tangent_basis(nrm);
    let ro = hp + nrm * 0.08;
    let rot = ign(px, py, salt + 11u) * 6.2831853;
    var gi_acc = vec3<f32>(0.0);

    for (var k = 0u; k < 4u; k = k + 1u) {
        let u1 = (f32(k) + 0.5) * 0.25;
        let phi = rot + f32(k) * 2.3999632;
        let r = sqrt(clamp(1.0 - u1 * 0.85, 0.08, 0.96));
        let z_up = sqrt(max(1.0 - r * r, 0.04));
        let bd = normalize(basis[0] * (cos(phi) * r) + basis[1] * (sin(phi) * r) + nrm * z_up);

        var ix = i32(floor(ro.x));
        var iy = i32(floor(ro.y));
        var iz = i32(floor(ro.z));
        let sx = select(-1, 1, bd.x >= 0.0);
        let sy = select(-1, 1, bd.y >= 0.0);
        let sz = select(-1, 1, bd.z >= 0.0);
        let tdx = select(1e9, abs(1.0 / bd.x), abs(bd.x) > 1e-6);
        let tdy = select(1e9, abs(1.0 / bd.y), abs(bd.y) > 1e-6);
        let tdz = select(1e9, abs(1.0 / bd.z), abs(bd.z) > 1e-6);
        var tmx = select((ro.x - f32(ix)) * tdx, (f32(ix + 1) - ro.x) * tdx, bd.x > 0.0);
        var tmy = select((ro.y - f32(iy)) * tdy, (f32(iy + 1) - ro.y) * tdy, bd.y > 0.0);
        var tmz = select((ro.z - f32(iz)) * tdz, (f32(iz + 1) - ro.z) * tdz, bd.z > 0.0);

        var dist = 0.0;
        var last_ax = 1u;
        var hit_b = false;
        for (var st = 0u; st < 28u; st = st + 1u) {
            if (dist > 16.0) { break; }
            if (tmx < tmy && tmx < tmz) {
                dist = tmx; ix = ix + sx; tmx = tmx + tdx; last_ax = 0u;
            } else if (tmy < tmz) {
                dist = tmy; iy = iy + sy; tmy = tmy + tdy; last_ax = 1u;
            } else {
                dist = tmz; iz = iz + sz; tmz = tmz + tdz; last_ax = 2u;
            }
            if (iy > i32(U.bmax.w)) { break; }
            let id = get_block_id(ix, iy, iz);
            if (id != 0u) {
                let v = palette[id];
                if ((v.flags & 4u) != 0u) { continue; }
                hit_b = true;
                let bcol = palette_rgb_lin(v.rgb);
                if ((v.flags & 2u) != 0u) {
                    // Direct emissive bounce (lanterns / torches / campfires / glowstone)!
                    let dist_f = 1.0 / (1.0 + 0.06 * dist * dist);
                    gi_acc = gi_acc + bcol * (2.9 * dist_f * rig.light_boost);
                } else {
                    var bn = vec3<f32>(0.0, 0.0, -f32(sz));
                    if (last_ax == 0u) { bn = vec3<f32>(-f32(sx), 0.0, 0.0); }
                    else if (last_ax == 1u) { bn = vec3<f32>(0.0, -f32(sy), 0.0); }
                    let ndl = max(dot(bn, sun), 0.0);
                    let bhp = ro + bd * dist;
                    let bsv = select(0.0, trace_shadow_trans(bhp + bn * 0.08, sun, 44.0), ndl > 0.05);
                    // Sunlit surface color bleeding + warm interior bounce fill!
                    let bounce_lit = rig.sun_col * (ndl * bsv * rig.sun_strength * 0.72) + vec3<f32>(0.18, 0.14, 0.11) * rig.sky_ambient;
                    gi_acc = gi_acc + bcol * bounce_lit;
                }
                break;
            }
        }
        if (!hit_b) {
            let sky_s = cinematic_sky_lin(bd, sun, rig, mode);
            gi_acc = gi_acc + sky_s * (0.78 * rig.sky_ambient);
        }
    }
    return gi_acc * 0.25;
}

/// Volumetric Height Fog + Tyndall God Rays (Sunbeams) + Emissive Point-Light Atmospheric Halos!
/// Uses smooth radial/boundary falloff so void-border AABBs NEVER show a hard fog box!
fn compute_volumetric_scatter(
    ray_o: vec3<f32>,
    rd: vec3<f32>,
    t_start: f32,
    t_end: f32,
    got_hit: bool,
    sun: vec3<f32>,
    rig: SkyLightRig,
    px: u32,
    py: u32,
    salt: u32,
) -> vec4<f32> {
    let fog_den = U.studio0.w;
    var scatter = vec3<f32>(0.0);
    var trans = 1.0;

    let vol_end = min(t_end, t_start + 185.0);
    if (fog_den > 0.001 && vol_end > t_start + 1.5) {
        let steps = 14u;
        let dt = (vol_end - t_start) / f32(steps);
        let j = ign(px, py, salt + 23u);
        let cos_th = dot(rd, sun);
        // Henyey-Greenstein phase function (g = 0.72 -> dramatic Tyndall sunbeam forward scatter!)
        let g = 0.72;
        let g2 = g * g;
        let denom = max(1.0 + g2 - 2.0 * g * cos_th, 0.025);
        let hg = (1.0 - g2) / (4.0 * 3.1415926 * denom * sqrt(denom));
        let phase_boost = clamp(hg * 4.2, 0.14, 5.8);
        let fog_base_y = U.bmin.y + 8.0;
        let b_center = (U.bmin.xyz + U.bmax.xyz) * 0.5;
        let b_half = max((U.bmax.xyz - U.bmin.xyz) * 0.5, vec3<f32>(4.0));
        let aerial_tint = mix(rig.mist_col, rig.horizon, 0.32);

        for (var i = 0u; i < steps; i = i + 1u) {
            let t = t_start + (f32(i) + j) * dt;
            let p = ray_o + rd * t;
            // Smooth ellipsoid fade to 0 at world AABB borders -> ZERO visible fog box on void worlds!
            let rel_n = (p - b_center) / b_half;
            let edge_w = smoothstep(1.0, 0.58, length(rel_n));
            if (edge_w < 0.002) { continue; }
            let h_rel = max(p.y - fog_base_y, 0.0);
            // Stratified Height Fog: dense valley/waterline mist + gentle aerial-perspective plane separation
            let valley_fall = exp(-h_rel * 0.032);
            let aerial_fall = exp(-h_rel * 0.0085);
            let depth_sep = smoothstep(14.0, 130.0, t);
            let sigma = (0.0014 * aerial_fall + 0.0052 * valley_fall + 0.0014 * depth_sep * aerial_fall) * fog_den * edge_w;
            let sv = trace_shadow_trans(p, sun, 96.0);
            let beam = rig.beam_col * (sv * phase_boost * rig.sun_strength * 0.56);
            let mist_col_step = mix(rig.mist_col, aerial_tint, depth_sep * 0.72);
            let mist = select(vec3<f32>(0.0), mist_col_step * (0.28 * rig.sky_ambient + 0.08 * depth_sep), got_hit);
            scatter = scatter + trans * sigma * dt * (beam + mist);
            if (got_hit) {
                trans = trans * exp(-sigma * dt * 0.88);
            }
        }
    }

    // Volumetric lantern / backlit-window atmospheric halos (with wider nocturnal mist bloom!)
    let n_lights = u32(clamp(U.bmin.w, 0.0, 64.0));
    if (n_lights > 0u) {
        let night_halo_boost = 1.0 + clamp((rig.light_boost - 1.5) * 0.35, 0.0, 0.65);
        let halo_scale = 0.068 * rig.light_boost * night_halo_boost;
        let max_perp2 = select(4.8, 9.6, rig.light_boost > 1.85);
        for (var li = 0u; li < n_lights; li = li + 1u) {
            let lp = U.lights_pos[li];
            let lc = U.lights_col[li];
            let to_l = lp.xyz - ray_o;
            let proj = dot(to_l, rd);
            if (proj <= 0.5 || proj >= t_end + 0.6) { continue; }
            let perp = to_l - rd * proj;
            let perp2 = dot(perp, perp);
            if (perp2 > max_perp2) { continue; }
            let core_glow = exp(-perp2 * 1.45);
            let soft_mist = exp(-perp2 * 0.34) * select(0.10, 0.24, rig.light_boost > 1.85);
            let glow = (core_glow + soft_mist) / (1.0 + 0.0020 * proj * proj);
            scatter = scatter + srgb_to_lin(lc.rgb) * (glow * lc.w * halo_scale);
        }
    }

    return vec4<f32>(scatter, trans);
}

/// Trace a single primary ray in Pro Cinematic Studio HDR Linear space!
fn trace_cinematic_sample(
    ray_o: vec3<f32>,
    rd: vec3<f32>,
    sun: vec3<f32>,
    rig: SkyLightRig,
    mode: i32,
    px: u32,
    py: u32,
    salt: u32,
) -> vec3<f32> {
    let bg_sky = cinematic_sky_lin(rd, sun, rig, mode);

    var t_en = 0.0;
    var t_ex = U.right.w;
    var hit_world = true;
    for (var a = 0u; a < 3u; a = a + 1u) {
        let rv = rd[a];
        let ov = ray_o[a];
        if (abs(rv) < 1e-7) {
            if (ov < U.bmin[a] || ov > U.bmax[a]) { hit_world = false; break; }
        } else {
            let inv = 1.0 / rv;
            var t0 = (U.bmin[a] - ov) * inv;
            var t1 = (U.bmax[a] - ov) * inv;
            if (t0 > t1) { let tmp = t0; t0 = t1; t1 = tmp; }
            t_en = max(t_en, t0);
            t_ex = min(t_ex, t1);
            if (t_en > t_ex) { hit_world = false; break; }
        }
    }
    if (!hit_world) {
        return bg_sky;
    }

    let start_t = max(t_en - 0.02, 0.0);
    let o = ray_o + rd * start_t;
    let step_x = select(-1, 1, rd.x >= 0.0);
    let step_y = select(-1, 1, rd.y >= 0.0);
    let step_z = select(-1, 1, rd.z >= 0.0);
    let tdx = select(1e9, abs(1.0 / rd.x), abs(rd.x) > 1e-7);
    let tdy = select(1e9, abs(1.0 / rd.y), abs(rd.y) > 1e-7);
    let tdz = select(1e9, abs(1.0 / rd.z), abs(rd.z) > 1e-7);

    var ix = i32(floor(o.x));
    var iy = i32(floor(o.y));
    var iz = i32(floor(o.z));
    var tmx = select((o.x - f32(ix)) * tdx, (f32(ix + 1) - o.x) * tdx, rd.x > 0.0);
    var tmy = select((o.y - f32(iy)) * tdy, (f32(iy + 1) - o.y) * tdy, rd.y > 0.0);
    var tmz = select((o.z - f32(iz)) * tdz, (f32(iz + 1) - o.z) * tdz, rd.z > 0.0);

    var acc_rgb = vec3<f32>(0.0);
    var acc_a = 0.0;
    var last_axis = 1u;
    var cur_t = 0.0;
    let limit_t = t_ex - start_t;
    var prev_id = 0u;
    var first_hit_d = t_ex;
    var got_first = false;
    var in_water_ray = false;
    let gi_str = U.studio1.x;
    let sun_soft = U.studio1.z;
    let water_refl_on = U.studio1.w > 0.5;

    for (var iter = 0u; iter < 16384u; iter = iter + 1u) {
        if (cur_t > limit_t || acc_a >= 0.97) { break; }
        let cx = div_floor16(ix);
        let sy = div_floor16(iy);
        let cz = div_floor16(iz);
        let pool = lookup_section(cx, sy, cz);

        if (pool == 0xFFFFFFFFu) {
            let tx16 = next_cell16_t(o.x, rd.x, cx);
            let ty16 = next_cell16_t(o.y, rd.y, sy);
            let tz16 = next_cell16_t(o.z, rd.z, cz);
            let jump_t = min(tx16, min(ty16, tz16));
            if (jump_t <= cur_t + 1e-4) {
                cur_t = cur_t + 0.01;
            } else {
                if (tx16 <= ty16 && tx16 <= tz16) { last_axis = 0u; }
                else if (ty16 <= tz16) { last_axis = 1u; }
                else { last_axis = 2u; }
                cur_t = jump_t + 1e-4;
            }
            let np = o + rd * cur_t;
            ix = i32(floor(np.x));
            iy = i32(floor(np.y));
            iz = i32(floor(np.z));
            tmx = select((o.x - f32(ix)) * tdx, (f32(ix + 1) - o.x) * tdx, rd.x > 0.0);
            tmy = select((o.y - f32(iy)) * tdy, (f32(iy + 1) - o.y) * tdy, rd.y > 0.0);
            tmz = select((o.z - f32(iz)) * tdz, (f32(iz + 1) - o.z) * tdz, rd.z > 0.0);
            prev_id = 0u;
            continue;
        }

        let next_t = min(tmx, min(tmy, tmz));
        let id = select(0u, read_block_in_sec(pool, mod16(ix), mod16(iy), mod16(iz)), iy <= i32(U.bmax.w));
        if (id != 0u) {
            let vis = palette[id];
            let is_trans = (vis.flags & 1u) != 0u;
            if (!(id == prev_id && is_trans)) {
                var did_hit = false;
                var hit_t = cur_t;
                var hit_axis = last_axis;
                var hit_sgn = 1.0;
                var nrm = vec3<f32>(0.0, 1.0, 0.0);
                var tex = vec4<f32>(0.0);
                var eff_flags = vis.flags;

                if (vis.custom_count > 0u) {
                    let lo = o - vec3<f32>(f32(ix), f32(iy), f32(iz));
                    let ch = test_custom_model(vis.custom_offset, vis.custom_count, lo, rd, max(cur_t, 0.0), next_t + 1e-4);
                    if (ch.hit) {
                        did_hit = true;
                        hit_t = ch.t;
                        hit_axis = ch.axis;
                        hit_sgn = ch.sgn;
                        nrm = ch.nrm;
                        tex = ch.tex;
                        if (ch.tint != 0u) {
                            eff_flags = (vis.flags & ~(7u << 4u)) | (2u << 4u);
                        } else {
                            eff_flags = vis.flags & ~(7u << 4u);
                        }
                    }
                } else {
                    let shape_bits = vis.tile_b_shape >> 16u;
                    let sh_id = shape_bits & 255u;
                    if (sh_id == 32u) {
                        let is_lava_f = ((shape_bits >> 12u) & 1u) != 0u;
                        var esg = -f32(step_z);
                        if (last_axis == 0u) { esg = -f32(step_x); }
                        else if (last_axis == 1u) { esg = -f32(step_y); }
                        let prev_same_f = is_same_fluid_id(prev_id, is_lava_f);
                        let lo = o - vec3<f32>(f32(ix), f32(iy), f32(iz));
                        let fh = test_fluid_sloped(ix, iy, iz, is_lava_f, lo, rd, max(cur_t, 0.0), next_t, last_axis, esg, prev_same_f);
                        if (fh.hit) {
                            did_hit = true;
                            hit_t = fh.t;
                            hit_axis = fh.axis;
                            hit_sgn = fh.sgn;
                            nrm = fh.nrm;
                            let hp0 = o + rd * fh.t;
                            let fu0 = clamp(hp0 - vec3<f32>(f32(ix), f32(iy), f32(iz)), vec3<f32>(0.0), vec3<f32>(0.9999));
                            var tile = vis.tiles_ts >> 16u;
                            var uv = vec2<f32>(fu0.x, 1.0 - fu0.y);
                            if (fh.axis == 1u) {
                                if (fh.sgn < 0.0) { tile = vis.tile_b_shape & 0xFFFFu; }
                                else { tile = select(vis.tiles_ts & 0xFFFFu, vis.tiles_ts >> 16u, fh.is_sloped); }
                                uv = vec2<f32>(fu0.x, fu0.z);
                            } else if (fh.axis == 0u) {
                                uv = vec2<f32>(fu0.z, 1.0 - fu0.y);
                            }
                            tex = sample_atlas(tile, uv.x, uv.y);
                        }
                    } else {
                        var sh = SubHit(false, cur_t, last_axis, 1.0);
                        if (sh_id == 0u) {
                            var sg = -f32(step_z);
                            if (last_axis == 0u) { sg = -f32(step_x); }
                            else if (last_axis == 1u) { sg = -f32(step_y); }
                            sh = SubHit(true, cur_t, last_axis, sg);
                        } else {
                            let lo = o - vec3<f32>(f32(ix), f32(iy), f32(iz));
                            sh = test_subblock(shape_bits, ix, iy, iz, lo, rd, max(cur_t, 0.0), next_t + 1e-4);
                        }
                        if (sh.hit) {
                            did_hit = true;
                            hit_t = sh.t;
                            hit_axis = sh.axis;
                            hit_sgn = sh.sgn;
                            let hp0 = o + rd * sh.t;
                            let fu0 = clamp(hp0 - vec3<f32>(f32(ix), f32(iy), f32(iz)), vec3<f32>(0.0), vec3<f32>(0.9999));
                            var tile = vis.tiles_ts >> 16u;
                            var uv = vec2<f32>(fu0.x, 1.0 - fu0.y);
                            nrm = vec3<f32>(0.0, 0.0, sh.sgn);
                            if (sh.axis == 1u) {
                                if (sh.sgn < 0.0) {
                                    tile = vis.tile_b_shape & 0xFFFFu;
                                    nrm = vec3<f32>(0.0, -1.0, 0.0);
                                } else {
                                    tile = vis.tiles_ts & 0xFFFFu;
                                    nrm = vec3<f32>(0.0, 1.0, 0.0);
                                }
                                uv = vec2<f32>(fu0.x, fu0.z);
                            } else if (sh.axis == 0u) {
                                uv = vec2<f32>(fu0.z, 1.0 - fu0.y);
                                nrm = vec3<f32>(sh.sgn, 0.0, 0.0);
                            }
                            tex = sample_atlas(tile, uv.x, uv.y);
                        }
                    }
                }

                // Pillar 2: translucent static water volume inside `waterlogged=true` blocks!
                let is_wl = (vis.flags & 256u) != 0u;
                if (is_wl) {
                    let solid_is_cutout_empty = did_hit && !is_trans && tex.a < 0.08;
                    let lo_w = o - vec3<f32>(f32(ix), f32(iy), f32(iz));
                    let wh_hit = test_waterlogged_hit(ix, iy, iz, prev_id, lo_w, rd, max(cur_t, 0.0), next_t + 1e-4);
                    if (wh_hit.hit && (!did_hit || wh_hit.t < hit_t - 1e-4 || solid_is_cutout_empty)) {
                        let hp_w = o + rd * wh_hit.t;
                        let fu_w = clamp(hp_w - vec3<f32>(f32(ix), f32(iy), f32(iz)), vec3<f32>(0.0), vec3<f32>(0.9999));
                        let total_dw = start_t + wh_hit.t;
                        if (!got_first) {
                            first_hit_d = total_dw;
                            got_first = true;
                        }
                        var w_uv = vec2<f32>(fu_w.x, 1.0 - fu_w.y);
                        var w_nrm = vec3<f32>(0.0, 0.0, wh_hit.sgn);
                        if (wh_hit.axis == 1u) {
                            w_uv = vec2<f32>(fu_w.x, fu_w.z);
                            w_nrm = vec3<f32>(0.0, wh_hit.sgn, 0.0);
                        } else if (wh_hit.axis == 0u) {
                            w_uv = vec2<f32>(fu_w.z, 1.0 - fu_w.y);
                            w_nrm = vec3<f32>(wh_hit.sgn, 0.0, 0.0);
                        }
                        let w_tex = sample_atlas(vis.water_tile, w_uv.x, w_uv.y);
                        let w_base_lin = srgb_to_lin(w_tex.rgb);
                        var w_lit_lin = w_base_lin * (rig.sky_ambient * 0.85 + 0.25);
                        var w_alpha = 0.56;
                        if (water_refl_on && wh_hit.axis == 1u && wh_hit.sgn > 0.0) {
                            in_water_ray = true;
                            let wave_n = water_wave_normal(hp_w, U.studio0.z);
                            let wn = normalize(vec3<f32>(w_nrm.x + wave_n.x, w_nrm.y * 0.65 + wave_n.y * 0.35, w_nrm.z + wave_n.z));
                            let ndotv = max(dot(-rd, wn), 0.02);
                            let fresnel = clamp(0.08 + 0.88 * pow(1.0 - ndotv, 4.2), 0.08, 0.94);
                            let rdir = reflect(rd, wn);
                            let refl_c = trace_reflection_ray(hp_w + vec3<f32>(0.0, 0.05, 0.0), rdir, sun, rig, mode);
                            let sv = trace_shadow_trans(hp_w + vec3<f32>(0.0, 0.08, 0.0), sun, 110.0);
                            let hvec = normalize(sun - rd);
                            let spec = pow(max(dot(wn, hvec), 0.0), 130.0) * sv * rig.sun_col * (rig.sun_strength * 2.4);
                            let deep_tint = vec3<f32>(0.02, 0.22, 0.34) * (0.45 + 0.65 * rig.sky_ambient);
                            let pt_w = gather_point_lights_cinematic(hp_w, wn, rig) * 0.50;
                            w_lit_lin = mix(deep_tint + pt_w, refl_c, clamp(fresnel * 1.22, 0.26, 0.92)) + spec;
                            w_alpha = clamp(0.52 + fresnel * 0.42, 0.52, 0.94);
                        } else {
                            in_water_ray = true;
                            let ndl_w = max(dot(w_nrm, sun), 0.0);
                            let sv_w = select(0.5, trace_shadow_trans(hp_w + w_nrm * 0.06, sun, 90.0), ndl_w > 0.01);
                            w_lit_lin = w_base_lin * (rig.sun_col * (ndl_w * sv_w * rig.sun_strength) + rig.horizon * (0.45 * rig.sky_ambient));
                        }
                        var w_col = w_lit_lin;
                        if (total_dw > U.up.w) {
                            let ft_w = clamp((total_dw - U.up.w) / max(U.right.w - U.up.w, 1.0), 0.0, 0.88);
                            w_col = mix(w_col, bg_sky, ft_w * ft_w);
                        }
                        let rem_w = 1.0 - acc_a;
                        acc_rgb = acc_rgb + w_col * w_alpha * rem_w;
                        acc_a = acc_a + w_alpha * rem_w;
                    }
                }

                if (did_hit) {
                    let hp = o + rd * hit_t;
                    let fu = clamp(hp - vec3<f32>(f32(ix), f32(iy), f32(iz)), vec3<f32>(0.0), vec3<f32>(0.9999));
                    let is_water = (vis.flags & 4u) != 0u;
                    let is_emissive = (vis.flags & 2u) != 0u;
                    var alpha = tex.a;
                    if (!is_trans) {
                        alpha = select(1.0, 0.0, alpha < 0.08);
                    } else if (is_water) {
                        alpha = 0.56;
                    } else if (alpha < 0.08) {
                        alpha = 0.0;
                    }

                    if (alpha > 0.01) {
                        let total_d = start_t + hit_t;
                        if (!got_first) {
                            first_hit_d = total_d;
                            got_first = true;
                        }
                        let base_srgb = apply_camera_tint(tex.rgb, eff_flags, hit_axis, hit_sgn);
                        let base_lin = srgb_to_lin(base_srgb);
                        var lit_lin = base_lin * 2.85;

                        if (is_water && water_refl_on && hit_axis == 1u && hit_sgn > 0.0) {
                            in_water_ray = true;
                            let wave_n = water_wave_normal(hp, U.studio0.z);
                            let wn = normalize(vec3<f32>(nrm.x + wave_n.x, nrm.y * 0.65 + wave_n.y * 0.35, nrm.z + wave_n.z));
                            let ndotv = max(dot(-rd, wn), 0.02);
                            let fresnel = clamp(0.08 + 0.88 * pow(1.0 - ndotv, 4.2), 0.08, 0.94);
                            let rdir = reflect(rd, wn);
                            let refl_c = trace_reflection_ray(hp + vec3<f32>(0.0, 0.05, 0.0), rdir, sun, rig, mode);
                            let sv = trace_shadow_trans(hp + vec3<f32>(0.0, 0.08, 0.0), sun, 110.0);
                            let hvec = normalize(sun - rd);
                            let spec = pow(max(dot(wn, hvec), 0.0), 130.0) * sv * rig.sun_col * (rig.sun_strength * 2.4);
                            let deep_tint = vec3<f32>(0.02, 0.22, 0.34) * (0.45 + 0.65 * rig.sky_ambient);
                            let pt_w = gather_point_lights_cinematic(hp, wn, rig) * 0.50;
                            lit_lin = mix(deep_tint + pt_w, refl_c, clamp(fresnel * 1.22, 0.26, 0.92)) + spec;
                            alpha = clamp(0.52 + fresnel * 0.42, 0.52, 0.94);
                        } else if (!is_emissive) {
                            let ndl = max(dot(nrm, sun), 0.0);
                            var sun_vis = 0.0;
                            if (ndl > 0.01) {
                                sun_vis = trace_soft_shadow(hp + nrm * 0.06, sun, px, py, salt, sun_soft);
                            }
                            let ao = compute_voxel_ao(ix, iy, iz, hit_axis, hit_sgn, fu);
                            let sun_direct = rig.sun_col * (ndl * sun_vis * rig.sun_strength);
                            let gi = select(
                                mix(rig.horizon * 0.40, rig.zenith * 0.65 + rig.horizon * 0.35, nrm.y * 0.5 + 0.5) * rig.sky_ambient,
                                trace_gi_irradiance(hp, nrm, sun, rig, mode, px, py, salt) * gi_str,
                                gi_str > 0.01
                            );
                            let pt_rgb = gather_point_lights_cinematic(hp, nrm, rig);
                            // Gentle face normal micro-contrast + voxel AO
                            let hemi_floor = mix(vec3<f32>(0.05, 0.045, 0.04), vec3<f32>(0.09, 0.095, 0.11), nrm.y * 0.5 + 0.5) * rig.sky_ambient;
                            var surf_base = base_lin;
                            let w_mode = u32(U.studio3.x + 0.5);
                            let w_int = U.studio3.y;
                            // Dynamic Weather Material Response (sky-exposed outdoor tops ONLY; covered interiors stay dry!)
                            if (w_mode == 1u && w_int > 0.05 && nrm.y > 0.72 && !in_water_ray) {
                                let sky_open = trace_shadow_trans(hp + vec3<f32>(0.0, 0.18, 0.0), vec3<f32>(0.0, 1.0, 0.0), 48.0);
                                if (sky_open > 0.5) {
                                    // Smooth procedural rainwater puddles & darkened wet stone/wood sheen!
                                    let p1 = sin(hp.x * 0.42 + cos(hp.z * 0.37) * 1.4) * cos(hp.z * 0.39 - sin(hp.x * 0.31) * 1.2);
                                    let p2 = sin(hp.x * 1.15 - hp.z * 0.92);
                                    let puddle = clamp(smoothstep(-0.15, 0.65, p1 * 0.75 + p2 * 0.25) * w_int, 0.0, 1.0);
                                    // Wet surfaces absorb more diffuse light (rich deeper stone/wood look!)
                                    surf_base = surf_base * mix(1.0, 0.64, clamp(0.45 * w_int + puddle * 0.45, 0.0, 0.92));
                                    let diff_wet = surf_base * (sun_direct + (gi + hemi_floor) * ao + pt_rgb);
                                    let r_ripple = water_wave_normal(hp * 1.65, U.studio0.z * 1.75);
                                    let wn_wet = normalize(mix(nrm, r_ripple, 0.38 * puddle));
                                    let ndv_w = max(dot(-rd, wn_wet), 0.03);
                                    let fr_w = clamp(0.05 + 0.86 * pow(1.0 - ndv_w, 4.0), 0.05, 0.90) * (0.28 + 0.72 * puddle);
                                    let refl_wet = trace_reflection_ray(hp + vec3<f32>(0.0, 0.06, 0.0), reflect(rd, wn_wet), sun, rig, mode);
                                    let hv_w = normalize(sun - rd);
                                    let sp_w = pow(max(dot(wn_wet, hv_w), 0.0), 96.0) * sun_vis * rig.sun_col * (rig.sun_strength * 1.25 * puddle);
                                    lit_lin = mix(diff_wet, refl_wet, clamp(fr_w * 0.72, 0.0, 0.68)) + sp_w;
                                } else {
                                    lit_lin = surf_base * (sun_direct + (gi + hemi_floor) * ao + pt_rgb);
                                }
                            } else if (w_mode == 2u && w_int > 0.05 && nrm.y > 0.72 && !in_water_ray) {
                                let sky_open = trace_shadow_trans(hp + vec3<f32>(0.0, 0.18, 0.0), vec3<f32>(0.0, 1.0, 0.0), 48.0);
                                if (sky_open > 0.5) {
                                    let s_pat = 0.62 + 0.38 * sin(hp.x * 0.55 + cos(hp.z * 0.48) * 1.3);
                                    let frost = clamp(s_pat * 0.80 * w_int, 0.0, 0.88);
                                    surf_base = mix(surf_base, vec3<f32>(0.90, 0.95, 1.00), frost);
                                }
                                lit_lin = surf_base * (sun_direct + (gi + hemi_floor) * ao + pt_rgb);
                            } else {
                                lit_lin = surf_base * (sun_direct + (gi + hemi_floor) * ao + pt_rgb);
                            }
                            if (in_water_ray) {
                                // Beer-Lambert crystal turquoise underwater light absorption!
                                lit_lin = lit_lin * vec3<f32>(0.34, 0.74, 0.88);
                            }
                        }

                        var col = lit_lin;
                        if (total_d > U.up.w) {
                            let ft = clamp((total_d - U.up.w) / max(U.right.w - U.up.w, 1.0), 0.0, 0.88);
                            col = mix(col, bg_sky, ft * ft);
                        }
                        let rem = 1.0 - acc_a;
                        acc_rgb = acc_rgb + col * alpha * rem;
                        acc_a = acc_a + alpha * rem;
                    }
                }
            }
        }
        prev_id = id;

        if (tmx < tmy && tmx < tmz) {
            cur_t = tmx; ix = ix + step_x; tmx = tmx + tdx; last_axis = 0u;
        } else if (tmy < tmz) {
            cur_t = tmy; iy = iy + step_y; tmy = tmy + tdy; last_axis = 1u;
        } else {
            cur_t = tmz; iz = iz + step_z; tmz = tmz + tdz; last_axis = 2u;
        }
    }

    let rem = max(1.0 - acc_a, 0.0);
    var prim_lin = acc_rgb + bg_sky * rem;
    // Apply Volumetric Fog & Tyndall God Rays!
    let vol = compute_volumetric_scatter(ray_o, rd, max(t_en, 0.5), first_hit_d, got_first, sun, rig, px, py, salt);
    prim_lin = prim_lin * vol.w + vol.xyz;
    return prim_lin;
}

fn encode_rgbe(hdr: vec3<f32>) -> u32 {
    let c = max(hdr, vec3<f32>(0.0));
    let v = max(c.x, max(c.y, c.z));
    if (v < 1e-6) {
        return 0u;
    }
    let e_int = clamp(i32(floor(log2(v))) + 129, 1, 255);
    let scale = exp2(f32(128 - e_int)) * 256.0;
    let r8 = u32(clamp(floor(c.x * scale), 0.0, 255.0));
    let g8 = u32(clamp(floor(c.y * scale), 0.0, 255.0));
    let b8 = u32(clamp(floor(c.z * scale), 0.0, 255.0));
    return r8 | (g8 << 8u) | (b8 << 16u) | (u32(e_int) << 24u);
}

fn hash21_w(p: vec2<f32>) -> f32 {
    let q = fract(p * vec2<f32>(123.34, 456.21));
    let d = dot(q, q + 45.32);
    return fract((q.x + d) * (q.y + d));
}

/// Multi-layer parallax Rain Streaks, Drifting Bokeh Snowflakes, & Glowing HDR Summer Fireflies!
/// Evaluated in linear HDR right before RGBE/Bloom so fireflies & rain glints naturally bloom!
fn eval_weather_overlay(uv: vec2<f32>, aspect: f32, time_s: f32, rig: SkyLightRig, w_mode: u32, w_int: f32) -> vec3<f32> {
    if (w_mode == 0u || w_int <= 0.01) {
        return vec3<f32>(0.0);
    }
    var acc = vec3<f32>(0.0);
    if (w_mode == 1u) {
        // 4 sparse, organic parallax rain curtains slanted ~10 deg by wind (zero screen-door grid!)
        let rain_col = mix(vec3<f32>(0.44, 0.56, 0.72), rig.horizon + vec3<f32>(0.24, 0.30, 0.38), 0.50);
        for (var l = 0u; l < 4u; l = l + 1u) {
            let fl = f32(l);
            let scale_x = 26.0 + fl * 17.0;
            let scale_y = 4.2 + fl * 2.6;
            let speed = 2.4 + fl * 1.1;
            let p = vec2<f32>((uv.x * aspect + uv.y * 0.14) * scale_x + fl * 11.7, uv.y * scale_y - time_s * speed);
            let cell = floor(p);
            let f = fract(p);
            let h1 = hash21_w(cell + vec2<f32>(fl * 19.1, 3.7));
            if (h1 > (0.81 - 0.11 * min(w_int, 1.35))) {
                let cx = 0.16 + 0.68 * hash21_w(cell + vec2<f32>(9.2, fl * 11.4));
                let y0 = 0.08 + 0.36 * hash21_w(cell + vec2<f32>(17.3, fl * 5.1));
                let ylen = 0.34 + 0.24 * hash21_w(cell + vec2<f32>(3.1, 29.7));
                let dx = abs(f.x - cx);
                let streak_w = 0.025 - fl * 0.003;
                let yt = clamp((f.y - y0) / ylen, 0.0, 1.0);
                let in_seg = select(0.0, 1.0, f.y >= y0 && f.y <= (y0 + ylen));
                let taper = smoothstep(0.0, 0.30, yt) * smoothstep(1.0, 0.55, yt) * in_seg;
                let line_mask = smoothstep(streak_w, 0.0, dx) * taper;
                let depth_fade = (1.0 - fl * 0.21) * 0.29 * w_int;
                acc = acc + rain_col * (line_mask * depth_fade);
            }
        }
    } else if (w_mode == 2u) {
        // 4 sparse parallax layers of gentle circular bokeh snowflakes (never obscures building silhouette!)
        let snow_col = mix(vec3<f32>(0.88, 0.94, 1.0), rig.horizon + vec3<f32>(0.42, 0.48, 0.56), 0.25);
        for (var l = 0u; l < 4u; l = l + 1u) {
            let fl = f32(l);
            let grid = 12.0 + fl * 8.5;
            let fall_sp = 0.24 + fl * 0.10;
            let sway = sin(time_s * (0.85 + fl * 0.25) + uv.y * 4.2 + fl * 2.1) * 0.28;
            let p = vec2<f32>((uv.x * aspect) * grid + sway + fl * 5.7, uv.y * grid - time_s * fall_sp * grid * 0.18);
            let cell = floor(p);
            let f = fract(p);
            let h1 = hash21_w(cell + vec2<f32>(fl * 31.3, 13.7));
            if (h1 > (0.82 - 0.11 * min(w_int, 1.35))) {
                let ox = 0.24 + 0.52 * hash21_w(cell + vec2<f32>(4.1, 17.9));
                let oy = 0.24 + 0.52 * hash21_w(cell + vec2<f32>(23.5, 6.3));
                let r_flake = (0.095 - fl * 0.015) * (0.65 + 0.65 * hash21_w(cell + vec2<f32>(1.7, 29.1)));
                let d = length(f - vec2<f32>(ox, oy));
                let flake = smoothstep(r_flake, r_flake * 0.12, d);
                let alpha = (0.56 - fl * 0.10) * min(w_int, 1.4);
                acc = acc + snow_col * (flake * alpha);
            }
        }
    } else if (w_mode == 3u) {
        // 3 depth layers of poetic, delicate Ghibli-style warm-gold HDR fireflies (strictly window-clamped -> ZERO cell seams!)
        let v_zone = smoothstep(0.16, 0.44, uv.y);
        for (var l = 0u; l < 3u; l = l + 1u) {
            let fl = f32(l);
            let grid = 7.5 + fl * 4.5;
            let p = vec2<f32>(uv.x * aspect * grid + fl * 3.9, uv.y * grid + fl * 2.3);
            let cell = floor(p);
            let f = fract(p);
            let h1 = hash21_w(cell + vec2<f32>(fl * 41.7, 7.3));
            if (h1 > (0.82 - 0.10 * min(w_int, 1.35)) && v_zone > 0.01) {
                let ph = h1 * 6.283185 + fl * 1.9;
                // Center strictly stays within [0.32, 0.68], so radius <= 0.28 NEVER touches cell borders [0, 1]!
                let ox = 0.5 + 0.18 * sin(time_s * (0.55 + 0.35 * h1) + ph);
                let oy = 0.5 + 0.18 * cos(time_s * (0.48 + 0.30 * fract(h1 * 7.3)) + ph * 1.3);
                let d = length(f - vec2<f32>(ox, oy));
                let cell_win = smoothstep(0.28, 0.05, d);
                if (cell_win > 0.001) {
                    let pulse = 0.32 + 0.68 * pow(sin(time_s * (1.7 + 1.4 * h1) + ph * 2.0) * 0.5 + 0.5, 2.0);
                    let core = smoothstep(0.042 - fl * 0.007, 0.0, d);
                    let halo = exp(-d * (22.0 + fl * 6.0)) * 0.34 * cell_win;
                    let gold_hdr = mix(vec3<f32>(3.6, 2.55, 0.48), vec3<f32>(2.4, 3.4, 0.72), fract(h1 * 13.7));
                    acc = acc + gold_hdr * ((core * 1.35 + halo) * pulse * (1.0 - fl * 0.20) * v_zone * w_int);
                }
            }
        }
    }
    return acc;
}

fn trace_standard_sample(
    ray_o: vec3<f32>,
    rd: vec3<f32>,
    sun: vec3<f32>,
    is_vanilla: bool,
    is_transparent_bg: bool,
) -> vec4<f32> {
    // Authentic Minecraft Java Vanilla Sky (#78A7FF zenith -> #C0D8FF horizon + crisp square clouds!)
    var bg_sky = sky_color(rd.y, dot(rd, sun), U.grid_min.w);
    if (is_vanilla) {
        let vy = clamp(rd.y, 0.0, 1.0);
        let t_m = U.grid_min.w;
        if (t_m == 1) {
            let zen = vec3<f32>(0.24, 0.36, 0.62);
            let hor = vec3<f32>(0.93, 0.55, 0.34);
            bg_sky = mix(hor, zen, pow(vy, 0.45));
        } else if (t_m == 2) {
            let zen = vec3<f32>(0.09, 0.14, 0.28);
            let hor = vec3<f32>(0.34, 0.36, 0.54);
            bg_sky = mix(hor, zen, pow(vy, 0.48));
        } else if (t_m == 3) {
            let zen = vec3<f32>(0.02, 0.03, 0.08);
            let hor = vec3<f32>(0.06, 0.09, 0.18);
            bg_sky = mix(hor, zen, pow(vy, 0.5));
        } else {
            let zen = vec3<f32>(0.470, 0.655, 1.000);
            let hor = vec3<f32>(0.753, 0.847, 1.000);
            bg_sky = mix(hor, zen, pow(vy, 0.52));
        }
        if (rd.y > 0.06) {
            let ct = (196.0 - ray_o.y) / rd.y;
            if (ct > 0.0 && ct < 1800.0) {
                let cp = (ray_o.xz + rd.xz * ct) * 0.026 + vec2<f32>(U.studio0.z * 0.08, 0.0);
                let cell = floor(cp);
                let h_cl = hash21_w(cell * 0.137 + vec2<f32>(11.3, 7.1));
                let h_nb = hash21_w((cell + vec2<f32>(1.0, 0.0)) * 0.137 + vec2<f32>(11.3, 7.1));
                if (h_cl > 0.72 || (h_cl > 0.58 && h_nb > 0.65)) {
                    let cloud_col = select(vec3<f32>(0.96, 0.98, 1.00), vec3<f32>(0.24, 0.28, 0.40), t_m == 3);
                    let fade = smoothstep(0.06, 0.22, rd.y) * (1.0 - smoothstep(700.0, 1750.0, ct));
                    bg_sky = mix(bg_sky, cloud_col, 0.80 * fade);
                }
            }
        }
    }

    var t_en = 0.0;
    var t_ex = U.right.w;
    var hit_world = true;
    for (var a = 0u; a < 3u; a = a + 1u) {
        let rv = rd[a];
        let ov = ray_o[a];
        if (abs(rv) < 1e-7) {
            if (ov < U.bmin[a] || ov > U.bmax[a]) { hit_world = false; break; }
        } else {
            let inv = 1.0 / rv;
            var t0 = (U.bmin[a] - ov) * inv;
            var t1 = (U.bmax[a] - ov) * inv;
            if (t0 > t1) { let tmp = t0; t0 = t1; t1 = tmp; }
            t_en = max(t_en, t0);
            t_ex = min(t_ex, t1);
            if (t_en > t_ex) { hit_world = false; break; }
        }
    }
    if (!hit_world) {
        if (is_transparent_bg) { return vec4<f32>(0.0, 0.0, 0.0, 0.0); }
        return vec4<f32>(clamp(bg_sky, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0);
    }

    let start_t = max(t_en - 0.02, 0.0);
    let o = ray_o + rd * start_t;
    let step_x = select(-1, 1, rd.x >= 0.0);
    let step_y = select(-1, 1, rd.y >= 0.0);
    let step_z = select(-1, 1, rd.z >= 0.0);
    let tdx = select(1e9, abs(1.0 / rd.x), abs(rd.x) > 1e-7);
    let tdy = select(1e9, abs(1.0 / rd.y), abs(rd.y) > 1e-7);
    let tdz = select(1e9, abs(1.0 / rd.z), abs(rd.z) > 1e-7);

    var ix = i32(floor(o.x));
    var iy = i32(floor(o.y));
    var iz = i32(floor(o.z));
    var tmx = select((o.x - f32(ix)) * tdx, (f32(ix + 1) - o.x) * tdx, rd.x > 0.0);
    var tmy = select((o.y - f32(iy)) * tdy, (f32(iy + 1) - o.y) * tdy, rd.y > 0.0);
    var tmz = select((o.z - f32(iz)) * tdz, (f32(iz + 1) - o.z) * tdz, rd.z > 0.0);

    var acc_rgb = vec3<f32>(0.0);
    var acc_a = 0.0;
    var last_axis = 1u;
    var cur_t = 0.0;
    let limit_t = t_ex - start_t;
    var prev_id = 0u;

    for (var iter = 0u; iter < 16384u; iter = iter + 1u) {
        if (cur_t > limit_t || acc_a >= 0.97) { break; }
        let cx = div_floor16(ix);
        let sy = div_floor16(iy);
        let cz = div_floor16(iz);
        let pool = lookup_section(cx, sy, cz);

        if (pool == 0xFFFFFFFFu) {
            let tx16 = next_cell16_t(o.x, rd.x, cx);
            let ty16 = next_cell16_t(o.y, rd.y, sy);
            let tz16 = next_cell16_t(o.z, rd.z, cz);
            let jump_t = min(tx16, min(ty16, tz16));
            if (jump_t <= cur_t + 1e-4) {
                cur_t = cur_t + 0.01;
            } else {
                if (tx16 <= ty16 && tx16 <= tz16) { last_axis = 0u; }
                else if (ty16 <= tz16) { last_axis = 1u; }
                else { last_axis = 2u; }
                cur_t = jump_t + 1e-4;
            }
            let np = o + rd * cur_t;
            ix = i32(floor(np.x));
            iy = i32(floor(np.y));
            iz = i32(floor(np.z));
            tmx = select((o.x - f32(ix)) * tdx, (f32(ix + 1) - o.x) * tdx, rd.x > 0.0);
            tmy = select((o.y - f32(iy)) * tdy, (f32(iy + 1) - o.y) * tdy, rd.y > 0.0);
            tmz = select((o.z - f32(iz)) * tdz, (f32(iz + 1) - o.z) * tdz, rd.z > 0.0);
            prev_id = 0u;
            continue;
        }

        let next_t = min(tmx, min(tmy, tmz));
        let id = select(0u, read_block_in_sec(pool, mod16(ix), mod16(iy), mod16(iz)), iy <= i32(U.bmax.w));
        if (id != 0u) {
            let vis = palette[id];
            let is_trans = (vis.flags & 1u) != 0u;
            if (!(id == prev_id && is_trans)) {
                var did_hit = false;
                var hit_t = cur_t;
                var hit_axis = last_axis;
                var hit_sgn = 1.0;
                var fshade = 0.86;
                var nrm = vec3<f32>(0.0, 1.0, 0.0);
                var tex = vec4<f32>(0.0);
                var eff_flags = vis.flags;

                if (vis.custom_count > 0u) {
                    let lo = o - vec3<f32>(f32(ix), f32(iy), f32(iz));
                    let ch = test_custom_model(vis.custom_offset, vis.custom_count, lo, rd, max(cur_t, 0.0), next_t + 1e-4);
                    if (ch.hit) {
                        did_hit = true;
                        hit_t = ch.t;
                        hit_axis = ch.axis;
                        hit_sgn = ch.sgn;
                        nrm = ch.nrm;
                        fshade = cm_shade_from_normal(ch.nrm);
                        tex = ch.tex;
                        if (ch.tint != 0u) {
                            eff_flags = (vis.flags & ~(7u << 4u)) | (2u << 4u);
                        } else {
                            eff_flags = vis.flags & ~(7u << 4u);
                        }
                    }
                } else {
                    let shape_bits = vis.tile_b_shape >> 16u;
                    let sh_id = shape_bits & 255u;
                    if (sh_id == 32u) {
                        let is_lava_f = ((shape_bits >> 12u) & 1u) != 0u;
                        var esg = -f32(step_z);
                        if (last_axis == 0u) { esg = -f32(step_x); }
                        else if (last_axis == 1u) { esg = -f32(step_y); }
                        let prev_same_f = is_same_fluid_id(prev_id, is_lava_f);
                        let lo = o - vec3<f32>(f32(ix), f32(iy), f32(iz));
                        let fh = test_fluid_sloped(ix, iy, iz, is_lava_f, lo, rd, max(cur_t, 0.0), next_t, last_axis, esg, prev_same_f);
                        if (fh.hit) {
                            did_hit = true;
                            hit_t = fh.t;
                            hit_axis = fh.axis;
                            hit_sgn = fh.sgn;
                            nrm = fh.nrm;
                            fshade = cm_shade_from_normal(fh.nrm);
                            let hp0 = o + rd * fh.t;
                            let fu0 = clamp(hp0 - vec3<f32>(f32(ix), f32(iy), f32(iz)), vec3<f32>(0.0), vec3<f32>(0.9999));
                            var tile = vis.tiles_ts >> 16u;
                            var uv = vec2<f32>(fu0.x, 1.0 - fu0.y);
                            if (fh.axis == 1u) {
                                if (fh.sgn < 0.0) { tile = vis.tile_b_shape & 0xFFFFu; fshade = 0.58; }
                                else { tile = select(vis.tiles_ts & 0xFFFFu, vis.tiles_ts >> 16u, fh.is_sloped); }
                                uv = vec2<f32>(fu0.x, fu0.z);
                            } else if (fh.axis == 0u) {
                                uv = vec2<f32>(fu0.z, 1.0 - fu0.y);
                                fshade = select(0.86, 0.78, fh.sgn < 0.0);
                            } else {
                                fshade = select(0.90, 0.72, fh.sgn < 0.0);
                            }
                            tex = sample_atlas(tile, uv.x, uv.y);
                        }
                    } else {
                        var sh = SubHit(false, cur_t, last_axis, 1.0);
                        if (sh_id == 0u) {
                            var sg = -f32(step_z);
                            if (last_axis == 0u) { sg = -f32(step_x); }
                            else if (last_axis == 1u) { sg = -f32(step_y); }
                            sh = SubHit(true, cur_t, last_axis, sg);
                        } else {
                            let lo = o - vec3<f32>(f32(ix), f32(iy), f32(iz));
                            sh = test_subblock(shape_bits, ix, iy, iz, lo, rd, max(cur_t, 0.0), next_t + 1e-4);
                        }
                        if (sh.hit) {
                            did_hit = true;
                            hit_t = sh.t;
                            hit_axis = sh.axis;
                            hit_sgn = sh.sgn;
                            let hp0 = o + rd * sh.t;
                            let fu0 = clamp(hp0 - vec3<f32>(f32(ix), f32(iy), f32(iz)), vec3<f32>(0.0), vec3<f32>(0.9999));
                            var tile = vis.tiles_ts >> 16u;
                            var uv = vec2<f32>(fu0.x, 1.0 - fu0.y);
                            fshade = select(0.90, 0.72, sh.sgn < 0.0);
                            nrm = vec3<f32>(0.0, 0.0, sh.sgn);
                            if (sh.axis == 1u) {
                                if (sh.sgn < 0.0) {
                                    tile = vis.tile_b_shape & 0xFFFFu;
                                    fshade = 0.58;
                                    nrm = vec3<f32>(0.0, -1.0, 0.0);
                                } else {
                                    tile = vis.tiles_ts & 0xFFFFu;
                                    fshade = 1.00;
                                    nrm = vec3<f32>(0.0, 1.0, 0.0);
                                }
                                uv = vec2<f32>(fu0.x, fu0.z);
                            } else if (sh.axis == 0u) {
                                uv = vec2<f32>(fu0.z, 1.0 - fu0.y);
                                fshade = select(0.86, 0.78, sh.sgn < 0.0);
                                nrm = vec3<f32>(sh.sgn, 0.0, 0.0);
                            }
                            tex = sample_atlas(tile, uv.x, uv.y);
                        }
                    }
                }

                // Pillar 2: translucent static water volume inside `waterlogged=true` blocks (Standard / Vanilla mode)!
                if ((vis.flags & 256u) != 0u) {
                    let solid_is_cutout_empty = did_hit && !is_trans && tex.a < 0.08;
                    let lo_w = o - vec3<f32>(f32(ix), f32(iy), f32(iz));
                    let wh_hit = test_waterlogged_hit(ix, iy, iz, prev_id, lo_w, rd, max(cur_t, 0.0), next_t + 1e-4);
                    if (wh_hit.hit && (!did_hit || wh_hit.t < hit_t - 1e-4 || solid_is_cutout_empty)) {
                        let hp_w = o + rd * wh_hit.t;
                        let fu_w = clamp(hp_w - vec3<f32>(f32(ix), f32(iy), f32(iz)), vec3<f32>(0.0), vec3<f32>(0.9999));
                        var w_uv = vec2<f32>(fu_w.x, 1.0 - fu_w.y);
                        var w_fsh = select(0.90, 0.72, wh_hit.sgn < 0.0);
                        var w_nrm = vec3<f32>(0.0, 0.0, wh_hit.sgn);
                        if (wh_hit.axis == 1u) {
                            w_uv = vec2<f32>(fu_w.x, fu_w.z);
                            w_fsh = select(1.00, 0.58, wh_hit.sgn < 0.0);
                            w_nrm = vec3<f32>(0.0, wh_hit.sgn, 0.0);
                        } else if (wh_hit.axis == 0u) {
                            w_uv = vec2<f32>(fu_w.z, 1.0 - fu_w.y);
                            w_fsh = select(0.86, 0.78, wh_hit.sgn < 0.0);
                            w_nrm = vec3<f32>(wh_hit.sgn, 0.0, 0.0);
                        }
                        let w_tex = sample_atlas(vis.water_tile, w_uv.x, w_uv.y);
                        var w_col = w_tex.rgb;
                        if (is_vanilla) {
                            let vf = select(select(0.80, 0.60, wh_hit.axis == 0u), select(1.00, 0.50, wh_hit.sgn < 0.0), wh_hit.axis == 1u);
                            w_col = w_tex.rgb * vf;
                        } else {
                            let sv_w = select(0.72, trace_shadow(hp_w + w_nrm * 0.06, sun, 110.0), dot(w_nrm, sun) > 0.05);
                            let sh_w = w_fsh * (0.45 + 0.55 * sv_w) * U.sun.w;
                            w_col = w_tex.rgb * sh_w;
                        }
                        let total_dw = start_t + wh_hit.t;
                        if (!is_transparent_bg && total_dw > U.up.w) {
                            let ft_w = clamp((total_dw - U.up.w) / max(U.right.w - U.up.w, 1.0), 0.0, 0.88);
                            w_col = mix(w_col, bg_sky, ft_w * ft_w);
                        }
                        let w_alpha = 0.58;
                        let rem_w = 1.0 - acc_a;
                        acc_rgb = acc_rgb + w_col * w_alpha * rem_w;
                        acc_a = acc_a + w_alpha * rem_w;
                    }
                }

                if (did_hit) {
                    let hp = o + rd * hit_t;
                    let fu = clamp(hp - vec3<f32>(f32(ix), f32(iy), f32(iz)), vec3<f32>(0.0), vec3<f32>(0.9999));
                    var alpha = tex.a;
                    let is_water = (vis.flags & 4u) != 0u;
                    if (!is_trans) {
                        alpha = select(1.0, 0.0, alpha < 0.08);
                    } else if (is_water) {
                        alpha = 0.58;
                    } else if (alpha < 0.08) {
                        alpha = 0.0;
                    }

                    if (alpha > 0.01) {
                        let base_rgb = apply_camera_tint(tex.rgb, eff_flags, hit_axis, hit_sgn);
                        let is_emissive = (vis.flags & 2u) != 0u;
                        var lit_rgb = base_rgb * select(1.22, 1.04, is_vanilla);
                        if (!is_emissive) {
                            let ao = compute_voxel_ao(ix, iy, iz, hit_axis, hit_sgn, fu);
                            if (is_vanilla) {
                                var v_face = 0.80;
                                if (hit_axis == 1u) {
                                    v_face = select(1.00, 0.50, hit_sgn < 0.0);
                                } else if (hit_axis == 0u) {
                                    v_face = 0.60;
                                }
                                let v_ao = 0.56 + 0.44 * ao;
                                var sky_tint = vec3<f32>(1.00, 1.00, 1.00);
                                if (U.grid_min.w == 1) {
                                    sky_tint = vec3<f32>(0.96, 0.82, 0.72);
                                } else if (U.grid_min.w == 2) {
                                    sky_tint = vec3<f32>(0.58, 0.62, 0.76);
                                } else if (U.grid_min.w == 3) {
                                    sky_tint = vec3<f32>(0.34, 0.39, 0.54);
                                }
                                let pt_rgb = gather_point_lights(hp, nrm, U.grid_min.w) * 0.85;
                                let light_col = max(sky_tint, pt_rgb * vec3<f32>(1.10, 0.96, 0.78));
                                lit_rgb = base_rgb * light_col * (v_face * v_ao);
                            } else {
                                var sun_vis = 0.55;
                                if (dot(nrm, sun) > 0.05) {
                                    sun_vis = trace_shadow(hp + nrm * 0.06, sun, 110.0);
                                }
                                let sh_f = fshade * (0.36 + 0.64 * sun_vis) * U.sun.w * ao;
                                let pt_rgb = gather_point_lights(hp, nrm, U.grid_min.w);
                                lit_rgb = base_rgb * (vec3<f32>(sh_f) + pt_rgb);
                            }
                        }
                        var col = lit_rgb;
                        let total_d = start_t + hit_t;
                        if (!is_transparent_bg && total_d > U.up.w) {
                            let ft = clamp((total_d - U.up.w) / max(U.right.w - U.up.w, 1.0), 0.0, 0.88);
                            col = mix(col, bg_sky, ft * ft);
                        }
                        let rem = 1.0 - acc_a;
                        acc_rgb = acc_rgb + col * alpha * rem;
                        acc_a = acc_a + alpha * rem;
                    }
                }
            }
        }
        prev_id = id;

        if (tmx < tmy && tmx < tmz) {
            cur_t = tmx; ix = ix + step_x; tmx = tmx + tdx; last_axis = 0u;
        } else if (tmy < tmz) {
            cur_t = tmy; iy = iy + step_y; tmy = tmy + tdy; last_axis = 1u;
        } else {
            cur_t = tmz; iz = iz + step_z; tmz = tmz + tdz; last_axis = 2u;
        }
    }

    if (is_transparent_bg) {
        return vec4<f32>(acc_rgb, clamp(acc_a, 0.0, 1.0));
    }
    let rem = max(1.0 - acc_a, 0.0);
    return vec4<f32>(clamp(acc_rgb + bg_sky * rem, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0);
}

@compute @workgroup_size(8, 8, 1)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let w = U.img_cfg.x;
    let h = U.img_cfg.y;
    let tx0 = U.tile_cfg.x;
    let ty0 = U.tile_cfg.y;
    let tw = U.tile_cfg.z;
    let th = U.tile_cfg.w;
    if (gid.x >= tw || gid.y >= th) { return; }
    let px = tx0 + gid.x;
    let py = ty0 + gid.y;
    if (px >= w || py >= h) { return; }
    let out_idx = gid.y * tw + gid.x;

    let sun = U.sun.xyz;
    let is_cinematic = U.studio0.x > 0.5;

    if (is_cinematic) {
        let mode = U.grid_min.w;
        var rig = eval_sky_rig(mode, sun.y);
        let w_mode = u32(U.studio3.x + 0.5);
        let w_int = U.studio3.y;
        if (w_mode == 1u && w_int > 0.01) {
            // Moody rainy storm atmosphere
            let storm_z = vec3<f32>(0.08, 0.12, 0.19) * max(rig.sky_ambient, 0.28);
            let storm_h = vec3<f32>(0.22, 0.28, 0.36) * max(rig.sky_ambient, 0.32);
            let blend_w = clamp(0.58 * w_int, 0.0, 0.82);
            rig.zenith = mix(rig.zenith, storm_z, blend_w);
            rig.horizon = mix(rig.horizon, storm_h, blend_w);
            rig.mist_col = mix(rig.mist_col, storm_h * 1.05, blend_w);
            rig.sun_strength = rig.sun_strength * (1.0 - 0.52 * min(w_int, 1.3));
            rig.sky_ambient = rig.sky_ambient * (1.0 + 0.14 * min(w_int, 1.2));
        } else if (w_mode == 2u && w_int > 0.01) {
            // Crisp wintry snow sky atmosphere
            let snow_z = vec3<f32>(0.26, 0.36, 0.50) * max(rig.sky_ambient, 0.35);
            let snow_h = vec3<f32>(0.58, 0.66, 0.76) * max(rig.sky_ambient, 0.38);
            let blend_w = clamp(0.48 * w_int, 0.0, 0.75);
            rig.zenith = mix(rig.zenith, snow_z, blend_w);
            rig.horizon = mix(rig.horizon, snow_h, blend_w);
            rig.mist_col = mix(rig.mist_col, snow_h, blend_w);
            rig.sun_strength = rig.sun_strength * (1.0 - 0.34 * min(w_int, 1.3));
        }
        let ssaa = select(1u, 2u, U.studio0.y >= 1.5);
        let dof_focus = max(U.studio2.x, 1.0);
        let dof_ap = max(U.studio2.y, 0.0);
        let use_dof = dof_ap > 0.001 && U.cam.w >= 0.0;
        let rgbe_out = U.studio2.w > 0.5;

        var n_samples = 1u;
        if (use_dof) {
            n_samples = select(4u, 16u, ssaa == 2u);
        } else if (ssaa == 2u) {
            n_samples = 4u;
        }

        let rgss = array<vec2<f32>, 4>(
            vec2<f32>(-0.375, -0.125),
            vec2<f32>( 0.125, -0.375),
            vec2<f32>( 0.375,  0.125),
            vec2<f32>(-0.125,  0.375)
        );
        let ign_base = ign(px, py, 17u) * 6.2831853;

        var lin_sum = vec3<f32>(0.0);
        for (var si = 0u; si < n_samples; si = si + 1u) {
            var off = vec2<f32>(0.0, 0.0);
            if (n_samples >= 4u) {
                off = rgss[si & 3u];
                if (si >= 4u) {
                    off = -off * 0.72;
                }
            }
            let ndc_x = 2.0 * ((f32(px) + 0.5 + off.x) / f32(w)) - 1.0;
            let ndc_y = 1.0 - 2.0 * ((f32(py) + 0.5 + off.y) / f32(h));
            var ray_o = U.cam.xyz;
            var rd = U.fwd.xyz;
            if (U.cam.w < 0.0) {
                let oh = -U.cam.w;
                let ow = -U.fwd.w;
                ray_o = U.cam.xyz + U.right.xyz * (ndc_x * ow) + U.up.xyz * (ndc_y * oh);
                rd = normalize(U.fwd.xyz);
            } else {
                rd = normalize(U.fwd.xyz + U.right.xyz * (ndc_x * U.fwd.w) + U.up.xyz * (ndc_y * U.cam.w));
                if (use_dof) {
                    // Physical Thin-Lens Optical Bokeh DOF (planar focal plane + golden-angle Vogel disk aperture!)
                    let ft = dof_focus / max(dot(rd, U.fwd.xyz), 0.12);
                    let focus_pt = ray_o + rd * ft;
                    let r_disk = sqrt((f32(si) + 0.5) / f32(n_samples)) * dof_ap;
                    let ang = f32(si) * 2.3999632 + ign_base;
                    ray_o = ray_o + (U.right.xyz * cos(ang) + U.up.xyz * sin(ang)) * r_disk;
                    rd = normalize(focus_pt - ray_o);
                }
            }
            lin_sum = lin_sum + trace_cinematic_sample(ray_o, rd, sun, rig, mode, px, py, si);
        }
        var hdr = (lin_sum / f32(n_samples)) * U.studio1.y;
        // Overlay animated Rain / Snow / Glowing HDR Fireflies BEFORE Bloom & ACES!
        if (w_mode != 0u && w_int > 0.01) {
            let suv = vec2<f32>((f32(px) + 0.5) / f32(w), (f32(py) + 0.5) / f32(h));
            hdr = hdr + eval_weather_overlay(suv, f32(w) / f32(h), U.studio0.z, rig, w_mode, w_int);
        }
        // Subtle cinema optical vignette
        let vuv = vec2<f32>((f32(px) + 0.5) / f32(w) - 0.5, (f32(py) + 0.5) / f32(h) - 0.5);
        let vig = 1.0 - dot(vuv, vuv) * 0.24;
        hdr = hdr * vig;
        if (rgbe_out) {
            out_pixels[out_idx] = encode_rgbe(hdr);
            return;
        }
        let mapped = lin_to_srgb(aces_filmic(hdr));
        let r8 = u32(clamp(mapped.x, 0.0, 1.0) * 255.0);
        let g8 = u32(clamp(mapped.y, 0.0, 1.0) * 255.0);
        let b8 = u32(clamp(mapped.z, 0.0, 1.0) * 255.0);
        out_pixels[out_idx] = r8 | (g8 << 8u) | (b8 << 16u) | (255u << 24u);
        return;
    }

    // ---- Standard Fast Preview & Authentic Minecraft Vanilla Shader Path (with 2x RGSS SSAA!) ----
    let is_vanilla = U.studio3.z > 0.5;
    let is_transparent_bg = U.studio3.w > 0.5;
    let ssaa_std = select(1u, 2u, U.studio0.y >= 1.5);
    let n_std = select(1u, 4u, ssaa_std == 2u);
    let rgss_std = array<vec2<f32>, 4>(
        vec2<f32>(-0.375, -0.125),
        vec2<f32>( 0.125, -0.375),
        vec2<f32>( 0.375,  0.125),
        vec2<f32>(-0.125,  0.375)
    );
    var sum_rgba = vec4<f32>(0.0);
    for (var si = 0u; si < n_std; si = si + 1u) {
        var off = vec2<f32>(0.0, 0.0);
        if (n_std >= 4u) {
            off = rgss_std[si & 3u];
        }
        let ndc_x = 2.0 * ((f32(px) + 0.5 + off.x) / f32(w)) - 1.0;
        let ndc_y = 1.0 - 2.0 * ((f32(py) + 0.5 + off.y) / f32(h));
        var ray_o = U.cam.xyz;
        var rd = U.fwd.xyz;
        if (U.cam.w < 0.0) {
            let oh = -U.cam.w;
            let ow = -U.fwd.w;
            ray_o = U.cam.xyz + U.right.xyz * (ndc_x * ow) + U.up.xyz * (ndc_y * oh);
            rd = normalize(U.fwd.xyz);
        } else {
            rd = normalize(U.fwd.xyz + U.right.xyz * (ndc_x * U.fwd.w) + U.up.xyz * (ndc_y * U.cam.w));
        }
        sum_rgba = sum_rgba + trace_standard_sample(ray_o, rd, sun, is_vanilla, is_transparent_bg);
    }
    let avg = sum_rgba / f32(n_std);

    if (is_transparent_bg) {
        if (avg.w <= 0.0005) {
            out_pixels[out_idx] = 0u;
        } else {
            let inv_a = 1.0 / clamp(avg.w, 0.0005, 1.0);
            let final_c = clamp(avg.xyz * inv_a, vec3<f32>(0.0), vec3<f32>(1.0));
            let r8 = u32(final_c.x * 255.0);
            let g8 = u32(final_c.y * 255.0);
            let b8 = u32(final_c.z * 255.0);
            let a8 = u32(clamp(avg.w, 0.0, 1.0) * 255.0);
            out_pixels[out_idx] = r8 | (g8 << 8u) | (b8 << 16u) | (a8 << 24u);
        }
        return;
    }

    let final_c = clamp(avg.xyz, vec3<f32>(0.0), vec3<f32>(1.0));
    let r8 = u32(final_c.x * 255.0);
    let g8 = u32(final_c.y * 255.0);
    let b8 = u32(final_c.z * 255.0);
    out_pixels[out_idx] = r8 | (g8 << 8u) | (b8 << 16u) | (255u << 24u);
}
