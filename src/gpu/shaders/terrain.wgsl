struct TerrainU {
    origin: vec4<i32>,   // x0, z0, cx, cz
    radii: vec4<i32>,    // rx, rz, w_span, d_span
    heights: vec4<i32>,  // base_y, water_y, peak_h, profile_id
    limits: vec4<i32>,   // min_y_clamp, max_y_clamp, plaza_y, seed
    plaza: vec4<f32>,    // plaza_r, 0, 0, 0
};

@group(0) @binding(0) var<uniform> T: TerrainU;
@group(0) @binding(1) var<storage, read_write> out_h: array<i32>;

fn hash2(x: i32, z: i32, seed: u32) -> f32 {
    var h = u32(x) * 374761393u + u32(z) * 668265263u + seed * 1274126177u;
    h = (h ^ (h >> 13u)) * 1274126177u;
    return f32((h ^ (h >> 16u)) & 0xFFFFu) / 65535.0;
}

fn sstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = clamp((x - e0) / max(e1 - e0, 1e-5), 0.0, 1.0);
    return t * t * (3.0 - 2.0 * t);
}

fn vnoise2(x: f32, z: f32, scale: f32, seed: u32) -> f32 {
    let sx = x / scale;
    let sz = z / scale;
    let ix = i32(floor(sx));
    let iz = i32(floor(sz));
    let fx = sx - f32(ix);
    let fz = sz - f32(iz);
    let ux = fx * fx * (3.0 - 2.0 * fx);
    let uz = fz * fz * (3.0 - 2.0 * fz);
    let a = mix(hash2(ix, iz, seed), hash2(ix + 1, iz, seed), ux);
    let b = mix(hash2(ix, iz + 1, seed), hash2(ix + 1, iz + 1, seed), ux);
    return mix(a, b, uz);
}

fn fbm2(x: f32, z: f32, seed: u32) -> f32 {
    return 0.55 * vnoise2(x, z, 140.0, seed)
        + 0.28 * vnoise2(x, z, 64.0, seed + 17u)
        + 0.12 * vnoise2(x, z, 28.0, seed + 31u)
        + 0.05 * vnoise2(x, z, 12.0, seed + 53u);
}

fn ridged2(x: f32, z: f32, seed: u32) -> f32 {
    let n1 = 1.0 - abs(2.0 * vnoise2(x, z, 130.0, seed) - 1.0);
    let n2 = 1.0 - abs(2.0 * vnoise2(x, z, 55.0, seed + 19u) - 1.0);
    let n3 = 1.0 - abs(2.0 * vnoise2(x, z, 24.0, seed + 37u) - 1.0);
    return clamp(0.55 * n1 * n1 + 0.30 * n2 * n2 + 0.15 * n3 * n3, 0.0, 1.0);
}

@compute @workgroup_size(16, 16, 1)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let w_span = u32(T.radii.z);
    let d_span = u32(T.radii.w);
    if (gid.x >= w_span || gid.y >= d_span) { return; }

    let wx = T.origin.x + i32(gid.x);
    let wz = T.origin.y + i32(gid.y);
    let cx = T.origin.z;
    let cz = T.origin.w;
    let rx = f32(T.radii.x);
    let rz = f32(T.radii.y);
    let base_y = f32(T.heights.x);
    let water_y = f32(T.heights.y);
    let peak_h = f32(T.heights.z);
    let prof = T.heights.w;
    let seed = u32(T.limits.w);

    let nx = f32(wx - cx) / rx;
    let nz = f32(wz - cz) / rz;
    let rad = sqrt(nx * nx + nz * nz);
    let rad_j = clamp(rad + (vnoise2(f32(wx), f32(wz), 80.0, seed + 13u) - 0.5) * 0.16, 0.0, 1.6);
    let taper = 1.0 - sstep(0.68, 0.97, rad_j);

    let f = fbm2(f32(wx), f32(wz), seed);
    let r = ridged2(f32(wx), f32(wz), seed + 7u);
    var hf = base_y;

    if (prof == 1) { // archipelago
        let c0 = rad_j / 0.30;
        let core = exp(-(c0 * c0));
        let r0 = (rad_j - 0.56) / 0.14;
        let ring = exp(-(r0 * r0)) * 0.42;
        let raw = (water_y - 8.0) + taper * (10.0 * f + core * peak_h * (0.45 + 0.55 * r) + ring * peak_h * 0.4 * f);
        hf = raw * taper + (water_y - 3.0) * (1.0 - taper);
    } else if (prof == 2) { // floating_realm
        let basin = sstep(0.20, 0.55, rad_j);
        let r0 = (rad_j - 0.64) / 0.16;
        let rim = exp(-(r0 * r0)) * peak_h * 0.55 * r;
        let raw = (base_y - 5.0) + taper * (12.0 * f + basin * 10.0 + rim);
        hf = raw * taper + base_y * (1.0 - taper);
    } else if (prof == 3) { // canyon_mesa
        let river_x = f32(cx) + sin(f32(wz) * 0.015) * (rx * 0.22);
        let gorge = sstep(14.0, 62.0, abs(f32(wx) - river_x));
        let raw = (0.35 + 0.65 * f) * peak_h * gorge * taper;
        let rem = raw - floor(raw / 14.0) * 14.0;
        let stepped = floor(raw / 14.0) * 14.0 + min(rem * 1.4, 14.0) * 0.25;
        hf = (base_y - 6.0) + stepped + (1.0 - gorge) * 2.0;
    } else if (prof == 4) { // hill (domain-warped organic rolling landform)
        let ws = max(min(rx, rz) * 0.55, 10.0);
        let ds = max(min(rx, rz) * 0.26, 5.0);
        let wxf = f32(wx);
        let wzf = f32(wz);
        let warp_x = (vnoise2(wxf + 37.0, wzf - 19.0, ws, seed + 41u) - 0.5) * 0.42
            + (vnoise2(wxf - 11.0, wzf + 29.0, ds, seed + 59u) - 0.5) * 0.18;
        let warp_z = (vnoise2(wxf - 23.0, wzf + 43.0, ws, seed + 71u) - 0.5) * 0.42
            + (vnoise2(wxf + 17.0, wzf - 31.0, ds, seed + 83u) - 0.5) * 0.18;
        let ex = nx + warp_x;
        let ez = nz + warp_z;
        let rx_rot = ex * 0.88 - ez * 0.47;
        let rz_rot = ex * 0.47 + ez * 0.88;
        let r_org = sqrt(rx_rot * rx_rot * 0.82 + rz_rot * rz_rot * 1.18);
        let env = 1.0 - sstep(0.08, 1.02, r_org);
        let undul = 0.65 * vnoise2(wxf, wzf, ws, seed + 97u)
            + 0.35 * vnoise2(wxf, wzf, ds, seed + 113u);
        let hill_factor = clamp(env * (0.72 + 0.42 * undul), 0.0, 1.08);
        hf = base_y + hill_factor * peak_h;
    } else if (prof == 5) { // flat
        hf = base_y;
    } else { // alpine_peaks
        let valley = sstep(0.14, 0.44, rad_j);
        let c0 = rad_j / 0.22;
        let center = exp(-(c0 * c0)) * 14.0;
        hf = base_y + taper * ((f - 0.42) * 12.0 + center) + valley * taper * peak_h * (0.32 * f + 0.68 * pow(r, 1.3));
    }

    if (T.plaza.x > 0.0) {
        let dp = sqrt(f32((wx - cx) * (wx - cx) + (wz - cz) * (wz - cz)));
        let bl = 1.0 - sstep(T.plaza.x * 0.72, T.plaza.x * 1.18, dp);
        hf = hf * (1.0 - bl) + f32(T.limits.z) * bl;
    }

    out_h[gid.y * w_span + gid.x] = clamp(i32(round(hf)), T.limits.x, T.limits.y);
}
