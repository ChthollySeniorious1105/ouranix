struct GpuBlockVis {
    tiles_ts: u32,
    tile_b_shape: u32,
    flags: u32,
    rgb: u32,
    custom_offset: u32,
    custom_count: u32,
    _pad0: u32,
    _pad1: u32,
};

struct MinimapU {
    grid_min: vec4<i32>,
    grid_dim: vec4<u32>,
    bounds_xz: vec4<i32>,
};

@group(0) @binding(0) var<uniform> M: MinimapU;
@group(0) @binding(1) var<storage, read> page_table: array<u32>;
@group(0) @binding(2) var<storage, read> section_blocks: array<u32>;
@group(0) @binding(3) var<storage, read> palette: array<GpuBlockVis>;
@group(0) @binding(4) var<storage, read_write> out_pixels: array<u32>;

fn top_hit(wx: i32, wz: i32) -> vec2<i32> {
    let cx = wx >> 4u;
    let cz = wz >> 4u;
    let gx = cx - M.grid_min.x;
    let gz = cz - M.grid_min.z;
    if (gx < 0 || gz < 0 || u32(gx) >= M.grid_dim.x || u32(gz) >= M.grid_dim.z) {
        return vec2<i32>(-99999, 0);
    }
    let lx = u32(wx & 15);
    let lz = u32(wz & 15);
    var gy = i32(M.grid_dim.y) - 1;
    loop {
        if (gy < 0) { break; }
        let pool = page_table[(u32(gy) * M.grid_dim.z + u32(gz)) * M.grid_dim.x + u32(gx)];
        if (pool != 0xFFFFFFFFu) {
            var ly = 15;
            loop {
                if (ly < 0) { break; }
                let idx = (u32(ly) << 8u) | (lz << 4u) | lx;
                let packed = section_blocks[pool * 2048u + (idx >> 1u)];
                let id = select(packed >> 16u, packed & 0xFFFFu, (idx & 1u) == 0u);
                if (id != 0u) {
                    return vec2<i32>((M.grid_min.y + gy) * 16 + ly, i32(id));
                }
                ly = ly - 1;
            }
        }
        gy = gy - 1;
    }
    return vec2<i32>(-99999, 0);
}

@compute @workgroup_size(16, 16, 1)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let sz = M.grid_dim.w;
    if (gid.x >= sz || gid.y >= sz) { return; }

    let span = f32(max(M.bounds_xz.y - M.bounds_xz.x, 1));
    let wx = M.bounds_xz.x + i32(((f32(gid.x) + 0.5) / f32(sz)) * span);
    let wz = M.bounds_xz.z + i32(((f32(gid.y) + 0.5) / f32(sz)) * span);

    let hit = top_hit(wx, wz);
    if (hit.y <= 0) {
        out_pixels[gid.y * sz + gid.x] = 14u | (18u << 8u) | (25u << 16u) | (255u << 24u);
        return;
    }
    let nw = top_hit(wx - 2, wz - 2);
    let h_nw = select(hit.x, nw.x, nw.y > 0);
    let shade = clamp(1.0 + clamp(f32(hit.x - h_nw) * 0.055, -0.28, 0.28), 0.65, 1.25);

    let rgb = palette[u32(hit.y)].rgb;
    let r = u32(clamp(f32((rgb >> 16u) & 255u) * shade, 0.0, 255.0));
    let g = u32(clamp(f32((rgb >> 8u) & 255u) * shade, 0.0, 255.0));
    let b = u32(clamp(f32(rgb & 255u) * shade, 0.0, 255.0));
    out_pixels[gid.y * sz + gid.x] = r | (g << 8u) | (b << 16u) | (255u << 24u);
}
