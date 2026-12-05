struct ErosionU {
    dims: vec4<u32>,     // w, d, num_droplets, max_lifetime
    params: vec4<f32>,   // inertia, capacity_mult, erode_speed, deposit_speed
    params2: vec4<f32>,  // evap_speed, gravity, min_slope, strength
    seed_cfg: vec4<u32>, // seed, wave, 0, 0
};

@group(0) @binding(0) var<uniform> E: ErosionU;
@group(0) @binding(1) var<storage, read_write> hmap: array<atomic<i32>>;
@group(0) @binding(2) var<storage, read_write> wear: array<atomic<i32>>;

fn rng_u32(v: u32) -> u32 {
    var x = v;
    x = (x ^ (x >> 16u)) * 0x45d9f3bu;
    x = (x ^ (x >> 16u)) * 0x45d9f3bu;
    return x ^ (x >> 16u);
}

fn read_h(ix: u32, iz: u32) -> f32 {
    return f32(atomicLoad(&hmap[iz * E.dims.x + ix])) / 1024.0;
}

fn add_h_and_wear(ix: u32, iz: u32, delta_f: f32) {
    let d_fp = i32(round(delta_f * 1024.0));
    if (d_fp != 0) {
        let idx = iz * E.dims.x + ix;
        atomicAdd(&hmap[idx], d_fp);
        atomicAdd(&wear[idx], d_fp);
    }
}

@compute @workgroup_size(64, 1, 1)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (gid.x >= E.dims.z) { return; }
    let w = E.dims.x;
    let d = E.dims.y;
    let s0 = rng_u32(gid.x * 1664525u + E.seed_cfg.x * 1013904223u + 374761393u);
    let s1 = rng_u32(s0 ^ 0x9e3779b9u);
    var px = 2.0 + f32(s0 & 0xFFFFu) / 65536.0 * f32(w - 5u);
    var pz = 2.0 + f32(s1 & 0xFFFFu) / 65536.0 * f32(d - 5u);

    var dx = 0.0;
    var dz = 0.0;
    var speed = 1.0;
    var water = 1.0;
    var sed = 0.0;

    let inertia = E.params.x;
    let cap_mul = E.params.y;
    let erode_sp = E.params.z;
    let dep_sp = E.params.w;
    let evap = E.params2.x;
    let grav = E.params2.y;
    let min_slope = E.params2.z;

    for (var step = 0u; step < E.dims.w; step = step + 1u) {
        let ix = u32(px);
        let iz = u32(pz);
        if (ix < 1u || iz < 1u || ix >= w - 2u || iz >= d - 2u) { break; }
        let fx = px - f32(ix);
        let fz = pz - f32(iz);

        let h00 = read_h(ix, iz);
        let h10 = read_h(ix + 1u, iz);
        let h01 = read_h(ix, iz + 1u);
        let h11 = read_h(ix + 1u, iz + 1u);

        let gx = (h10 - h00) * (1.0 - fz) + (h11 - h01) * fz;
        let gz = (h01 - h00) * (1.0 - fx) + (h11 - h10) * fx;
        let old_h = (h00 * (1.0 - fx) + h10 * fx) * (1.0 - fz) + (h01 * (1.0 - fx) + h11 * fx) * fz;

        dx = dx * inertia - gx * (1.0 - inertia);
        dz = dz * inertia - gz * (1.0 - inertia);
        let dlen = sqrt(dx * dx + dz * dz);
        if (dlen < 1e-5) {
            let ang = f32(rng_u32(s0 + step * 97u) & 1023u) * 0.0061359;
            dx = cos(ang);
            dz = sin(ang);
        } else {
            dx = dx / dlen;
            dz = dz / dlen;
        }

        let nx = px + dx;
        let nz = pz + dz;
        if (nx < 2.0 || nz < 2.0 || nx >= f32(w - 3u) || nz >= f32(d - 3u)) { break; }

        let nix = u32(nx);
        let niz = u32(nz);
        let nfx = nx - f32(nix);
        let nfz = nz - f32(niz);
        let nh00 = read_h(nix, niz);
        let nh10 = read_h(nix + 1u, niz);
        let nh01 = read_h(nix, niz + 1u);
        let nh11 = read_h(nix + 1u, niz + 1u);
        let new_h = (nh00 * (1.0 - nfx) + nh10 * nfx) * (1.0 - nfz) + (nh01 * (1.0 - nfx) + nh11 * nfx) * nfz;
        let dh = new_h - old_h;
        let dh_c = clamp(dh, -2.0, 2.0);
        let max_step = clamp(0.24 * E.params2.w, 0.08, 0.40);

        let cap = clamp(max(-dh_c * speed * water * cap_mul, min_slope), 0.0, 3.0);
        if (sed > cap || dh_c > 0.0) {
            let dep_raw = select((sed - cap) * dep_sp, min(dh_c, sed), dh_c > 0.0);
            let dep = clamp(dep_raw, 0.0, max_step);
            sed = clamp(sed - dep, 0.0, 3.0);
            add_h_and_wear(ix, iz, dep * (1.0 - fx) * (1.0 - fz));
            add_h_and_wear(ix + 1u, iz, dep * fx * (1.0 - fz));
            add_h_and_wear(ix, iz + 1u, dep * (1.0 - fx) * fz);
            add_h_and_wear(ix + 1u, iz + 1u, dep * fx * fz);
        } else {
            let ero = clamp(min((cap - sed) * erode_sp, -dh_c * 0.5), 0.0, max_step);
            sed = clamp(sed + ero, 0.0, 3.0);
            // Smooth 3x3 cross/diamond erosion brush (prevents jagged 1px spikes!)
            add_h_and_wear(ix, iz, -ero * 0.40);
            add_h_and_wear(ix + 1u, iz, -ero * 0.15);
            add_h_and_wear(ix - 1u, iz, -ero * 0.15);
            add_h_and_wear(ix, iz + 1u, -ero * 0.15);
            add_h_and_wear(ix, iz - 1u, -ero * 0.15);
        }

        speed = sqrt(clamp(speed * speed - dh_c * grav, 0.05, 9.0));
        water = water * (1.0 - evap);
        if (water < 0.02) { break; }
        px = nx;
        pz = nz;
    }
}
