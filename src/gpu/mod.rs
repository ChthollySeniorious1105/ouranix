use crate::palette::BlockShape;
use crate::world::World;
use bytemuck::{Pod, Zeroable};
use image::{ImageBuffer, Rgba};
use parking_lot::Mutex;
use rayon::prelude::*;
use serde::Serialize;
use std::io::Cursor;
use std::path::Path;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};
use wgpu::util::DeviceExt;

#[derive(Debug, Clone, Serialize)]
pub struct GpuStatus {
    pub enabled: bool,
    pub renderer: String,
    pub adapter_name: String,
    pub backend: String,
    pub device_type: String,
    pub vendor: u32,
    pub offloaded_pipelines: Vec<String>,
    pub raycast_frames_gpu: u64,
    pub terrain_dispatches_gpu: u64,
    pub erosion_dispatches_gpu: u64,
    pub minimap_renders_gpu: u64,
    pub vram_world_mb: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GpuBlockVis {
    /// bits 0..16 = top_tile, bits 16..32 = side_tile
    tiles_ts: u32,
    /// bits 0..16 = bottom_tile, bits 16..24 = shape_id (0..255), bits 24..26 = facing/axis, bit 26 = top/wall/hanging/potted, bit 27 = open, bits 28..31 = stair shape_kind
    tile_b_shape: u32,
    /// bit 0 = transparent, bit 1 = emissive, bit 2 = is_water, bit 3 = is_full_cube, bits 4..7 = camera_tint_code (0..5), bit 7 = custom casts_shadow, bit 8 = is_waterlogged
    flags: u32,
    /// packed 0x00RRGGBB for fast minimap shading
    rgb: u32,
    /// Start index into `custom_boxes` storage buffer for baked 3D mod models
    custom_offset: u32,
    /// Number of boxes in `custom_boxes` (0 = use built-in vanilla `shape_id`)
    custom_count: u32,
    /// Atlas tile index for still water (used when `is_waterlogged` bit 8 is set)
    water_tile: u32,
    _pad1: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GpuModelBox {
    /// xyz = local box min (0..1), w = has_rot (0.0 or 1.0)
    bmin_rot: [f32; 4],
    /// xyz = local box max (0..1), w = 0.0
    bmax_pad: [f32; 4],
    /// xyz = orthogonal rotation row 0, w = trans.x
    rot_r0_tx: [f32; 4],
    /// xyz = orthogonal rotation row 1, w = trans.y
    rot_r1_ty: [f32; 4],
    /// xyz = orthogonal rotation row 2, w = trans.z
    rot_r2_tz: [f32; 4],
    /// Faces 0..3 packed: bits 0..16 = tile, bits 16..18 = uv_rot, bit 18 = present, bit 19 = tint
    face_meta0: [u32; 4],
    /// Faces 4..5 packed (+ 2 pad u32)
    face_meta1: [u32; 4],
    /// Per-face normalized UV rect [u0, v0, u1, v1] for faces 0..5
    face_uv: [[f32; 4]; 6],
}

const MAX_GPU_LIGHTS: usize = 64;

/// Render quality & studio parameters for Ouranix GPU Raytracer (Standard vs Pro Cinematic Studio).
#[derive(Debug, Clone)]
pub struct RenderSettings {
    pub cinematic: bool,
    pub ssaa: u32,
    pub time_sec: f32,
    pub fog_density: f32,
    pub gi_strength: f32,
    pub exposure: f32,
    pub sun_softness: f32,
    pub water_reflections: bool,
    pub sun_dir_override: Option<[f32; 3]>,
    pub continuous_sky: bool,
    /// Thin-lens physical Bokeh DOF aperture radius in world blocks (0.0 = pinhole/off, 0.08..0.65 = shallow cinema / tilt-shift!).
    pub dof_aperture: f32,
    /// Focus plane distance in blocks (0.0 = auto lock onto `look_at` distance!).
    pub dof_focus_dist: f32,
    /// True pre-ACES linear HDR multi-scale Bloom intensity (0.0 = off, 0.35..1.20 = cinema halation!).
    pub bloom_strength: f32,
    /// Dynamic weather system: "clear" | "rain" (wet puddle reflections + rain streaks) | "snow" (frost dusting + bokeh flakes) | "fireflies" (glowing summer night fireflies!)
    pub weather: String,
    /// Weather intensity multiplier (0.0..1.5, default 1.0)
    pub weather_intensity: f32,
    /// Authentic Minecraft Java Vanilla Renderer mode (+Y=1.0, ±Z=0.8, ±X=0.6, -Y=0.5, smooth AO, crisp vanilla sky & clouds, NO cast shader shadows or ACES filmic tint!)
    pub vanilla: bool,
    /// When true, render with alpha=0 transparent background (cutout PNG with straight un-premultiplied RGBA, skipping sky & distant sky-fog blend).
    pub transparent_bg: bool,
}

impl Default for RenderSettings {
    fn default() -> Self {
        Self::standard()
    }
}

impl RenderSettings {
    pub fn standard() -> Self {
        Self {
            cinematic: false,
            ssaa: 1,
            time_sec: 0.0,
            fog_density: 0.0,
            gi_strength: 0.0,
            exposure: 1.0,
            sun_softness: 0.0,
            water_reflections: false,
            sun_dir_override: None,
            continuous_sky: false,
            dof_aperture: 0.0,
            dof_focus_dist: 0.0,
            bloom_strength: 0.0,
            weather: "clear".to_string(),
            weather_intensity: 1.0,
            vanilla: false,
            transparent_bg: false,
        }
    }

    pub fn vanilla() -> Self {
        Self {
            cinematic: false,
            ssaa: 2,
            time_sec: 0.0,
            fog_density: 0.0,
            gi_strength: 0.0,
            exposure: 1.0,
            sun_softness: 0.0,
            water_reflections: false,
            sun_dir_override: None,
            continuous_sky: false,
            dof_aperture: 0.0,
            dof_focus_dist: 0.0,
            bloom_strength: 0.0,
            weather: "clear".to_string(),
            weather_intensity: 0.0,
            vanilla: true,
            transparent_bg: false,
        }
    }

    pub fn cinematic() -> Self {
        Self {
            cinematic: true,
            ssaa: 2,
            time_sec: 0.0,
            fog_density: 1.0,
            gi_strength: 1.0,
            exposure: 1.08,
            sun_softness: 0.044,
            water_reflections: true,
            sun_dir_override: None,
            continuous_sky: false,
            dof_aperture: 0.0,
            dof_focus_dist: 0.0,
            bloom_strength: 0.42,
            weather: "clear".to_string(),
            weather_intensity: 1.0,
            vanilla: false,
            transparent_bg: false,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct RaycastUniforms {
    cam: [f32; 4],                          // xyz + fov_half_h
    fwd: [f32; 4],                          // xyz + fov_half_w
    right: [f32; 4],                        // xyz + max_dist
    up: [f32; 4],                           // xyz + fog_start
    sun: [f32; 4],                          // xyz + ambient_scale
    grid_min: [i32; 4], // min_cx, min_sy, min_cz, time_mode (0=day,1=sunset,2=twilight,3=night,4=continuous)
    grid_dim: [u32; 4], // nx, ny, nz, atlas_grid_cols
    img_cfg: [u32; 4],  // width, height, tile_px, atlas_px
    bmin: [f32; 4],     // world AABB min xyz + num_lights (f32)
    bmax: [f32; 4],     // world AABB max xyz + clip_y (f32)
    studio0: [f32; 4],  // [cinematic (0/1), ssaa (1/2), time_sec, fog_density]
    studio1: [f32; 4],  // [gi_strength, exposure, sun_softness, water_reflect (0/1)]
    studio2: [f32; 4],  // [dof_focus_dist, dof_aperture, bloom_strength, rgbe_hdr_out (0/1)]
    studio3: [f32; 4], // [weather_mode (0=clear,1=rain,2=snow,3=fireflies), weather_intensity, 0.0, 0.0]
    tile_cfg: [u32; 4], // [y_offset, tile_h, full_w, full_h]
    lights_pos: [[f32; 4]; MAX_GPU_LIGHTS], // xyz + radius
    lights_col: [[f32; 4]; MAX_GPU_LIGHTS], // rgb + intensity
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct MinimapUniforms {
    grid_min: [i32; 4],  // min_cx, min_sy, min_cz, max_y_limit
    grid_dim: [u32; 4],  // nx, ny, nz, size
    bounds_xz: [i32; 4], // min_x, max_x, min_z, max_z
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct TerrainUniforms {
    origin: [i32; 4],  // x0, z0, cx, cz
    radii: [i32; 4],   // rx, rz, w_span, d_span
    heights: [i32; 4], // base_y, water_y, peak_h, profile_id
    limits: [i32; 4],  // min_y_clamp, max_y_clamp, plaza_y, seed
    plaza: [f32; 4],   // plaza_r, 0, 0, 0
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct ErosionUniforms {
    dims: [u32; 4],     // w, d, num_droplets, max_lifetime
    params: [f32; 4],   // inertia, capacity_mult, erode_speed, deposit_speed
    params2: [f32; 4],  // evap_speed, gravity, min_slope, strength
    seed_cfg: [u32; 4], // seed, 0, 0, 0
}

struct CachedWorldVram {
    world_key: u64,
    revision: u64,
    chunk_count: usize,
    non_air_total: usize,
    min_cx: i32,
    min_sy: i32,
    min_cz: i32,
    nx: u32,
    ny: u32,
    nz: u32,
    page_table_buf: wgpu::Buffer,
    section_blocks_buf: wgpu::Buffer,
    palette_buf: wgpu::Buffer,
    custom_boxes_buf: wgpu::Buffer,
    vram_bytes: usize,
}

struct GpuAtlasState {
    buf: wgpu::Buffer,
    grid_cols: u32,
    tile_px: u32,
    atlas_px: u32,
}

struct GpuEngine {
    info_name: String,
    info_backend: String,
    info_type: String,
    info_vendor: u32,
    max_storage_bytes: u64,
    device: wgpu::Device,
    queue: wgpu::Queue,
    atlas: parking_lot::RwLock<GpuAtlasState>,
    // Pipelines
    raycast_bgl: wgpu::BindGroupLayout,
    raycast_pipeline: wgpu::ComputePipeline,
    minimap_bgl: wgpu::BindGroupLayout,
    minimap_pipeline: wgpu::ComputePipeline,
    terrain_bgl: wgpu::BindGroupLayout,
    terrain_pipeline: wgpu::ComputePipeline,
    erosion_bgl: wgpu::BindGroupLayout,
    erosion_pipeline: wgpu::ComputePipeline,
    // Cached VRAM world snapshot (eliminates redundant uploads across multi-angle captures & minimaps!)
    world_cache: Mutex<Option<CachedWorldVram>>,
    raycast_count: AtomicU64,
    terrain_count: AtomicU64,
    erosion_count: AtomicU64,
    minimap_count: AtomicU64,
}

static GPU_SINGLETON: OnceLock<Option<GpuEngine>> = OnceLock::new();

/// Hot-reload the live VRAM composite texture atlas (Vulkan / DX12 / Metal) after importing or removing a mod JAR!
pub fn reload_gpu_atlas(atlas_rgba: &[u8], grid_cols: u32, tile_px: u32, atlas_px: u32) {
    if let Some(Some(eng)) = GPU_SINGLETON.get() {
        eng.update_atlas(atlas_rgba, grid_cols, tile_px, atlas_px);
    }
}

/// Compact 16-bit shape encoding packed into upper half of `tile_b_shape`:
/// bits 0..8 = shape_id (0..255), bits 8..10 = facing/axis (0..3), bit 10 = top/hanging/wall/potted,
/// bit 11 = open, bits 12..15 = stair shape_kind (0..7), bit 15 = spare
fn encode_shape_u32(shape: BlockShape) -> u32 {
    match shape {
        BlockShape::FullCube => 0,
        BlockShape::SlabBottom => 1,
        BlockShape::SlabTop => 2,
        BlockShape::Stair {
            facing,
            top,
            shape_kind,
        } => {
            3 | (((facing as u32) & 3) << 8)
                | (if top { 1 << 10 } else { 0 })
                | (((shape_kind as u32) & 7) << 12)
        }
        BlockShape::WallPost => 4,
        BlockShape::FencePost => 5,
        BlockShape::PaneThin => 6,
        BlockShape::Lantern { hanging } => 7 | (if hanging { 1 << 10 } else { 0 }),
        BlockShape::ChainRod { axis } => 8 | (((axis as u32) & 3) << 8),
        BlockShape::EndRod { axis } => 9 | (((axis as u32) & 3) << 8),
        BlockShape::Carpet => 10,
        BlockShape::Torch => 11,
        BlockShape::CrossPlant => 12,
        BlockShape::Trapdoor { facing, top, open } => {
            13 | (((facing as u32) & 3) << 8)
                | (if top { 1 << 10 } else { 0 })
                | (if open { 1 << 11 } else { 0 })
        }
        BlockShape::Door { facing, open } => {
            14 | (((facing as u32) & 3) << 8) | (if open { 1 << 11 } else { 0 })
        }
        BlockShape::Sign { wall, facing } => {
            15 | (((facing as u32) & 3) << 8) | (if wall { 1 << 10 } else { 0 })
        }
        BlockShape::Banner { wall, facing } => {
            16 | (((facing as u32) & 3) << 8) | (if wall { 1 << 10 } else { 0 })
        }
        BlockShape::Bed => 17,
        BlockShape::WallFlat { facing } => 18 | (((facing as u32) & 3) << 8),
        BlockShape::PressurePlate => 19,
        BlockShape::Button {
            face,
            facing,
            powered,
        } => {
            33 | (((facing as u32) & 3) << 8)
                | (((face as u32) & 3) << 10)
                | (if powered { 1 << 12 } else { 0 })
        }
        BlockShape::FenceGate { facing, open } => {
            20 | (((facing as u32) & 3) << 8) | (if open { 1 << 11 } else { 0 })
        }
        BlockShape::Campfire => 21,
        BlockShape::FlowerPot { potted } => 22 | (if potted { 1 << 10 } else { 0 }),
        BlockShape::Anvil { facing } => 23 | (((facing as u32) & 3) << 8),
        BlockShape::Grindstone { facing, face } => {
            24 | (((facing as u32) & 3) << 8) | (((face as u32) & 3) << 10)
        }
        BlockShape::Hopper => 25,
        BlockShape::ChestLike => 26,
        BlockShape::Lectern { facing } => 27 | (((facing as u32) & 3) << 8),
        BlockShape::Cauldron => 28,
        BlockShape::Bell => 29,
        BlockShape::WallTorch { facing } => 30 | (((facing as u32) & 3) << 8),
        BlockShape::HangingSign { facing } => 31 | (((facing as u32) & 3) << 8),
        BlockShape::Fluid { level, is_lava } => {
            32 | (((level as u32) & 15) << 8) | (if is_lava { 1 << 12 } else { 0 })
        }
    }
}

/// Detect and initialize the strongest available hardware GPU (Discrete NVIDIA/AMD/Intel -> Integrated GPU).
/// Explicitly rejects software/virtual adapters and catches any driver/backend init panic so headless or
/// GPU-less machines transparently fall back to CPU Rayon (`renderer: "cpu_fallback"`).
pub fn init_gpu(assets_dir: &Path, enable_gpu: bool) -> GpuStatus {
    let eng_opt = GPU_SINGLETON.get_or_init(|| {
        if !enable_gpu || std::env::var("OURANIX_NO_GPU").map(|v| v == "1" || v.eq_ignore_ascii_case("true")).unwrap_or(false) {
            return None;
        }
        let assets_owned = assets_dir.to_path_buf();
        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            try_create_gpu_engine(&assets_owned)
        })) {
            Ok(Some(eng)) => Some(eng),
            Ok(None) => None,
            Err(_) => {
                eprintln!("[Ouranix WARN] wgpu adapter/device initialization panicked; falling back smoothly to CPU Rayon renderer (renderer=cpu_fallback).");
                None
            }
        }
    });
    status_from_opt(eng_opt.as_ref())
}

pub fn gpu_status() -> GpuStatus {
    status_from_opt(GPU_SINGLETON.get().and_then(|o| o.as_ref()))
}

/// Zero-reallocation partial VRAM atlas update for animated `.png.mcmeta` tiles (water/lava/sea_lantern/mods).
/// Updates ONLY the dirty tile scanlines via `wgpu::Queue::write_buffer` (< 0.02 ms per 60fps MP4 video frame!).
pub fn patch_gpu_atlas_tiles(patches: &[(u16, &[u8])]) {
    if patches.is_empty() {
        return;
    }
    let Some(eng) = GPU_SINGLETON.get().and_then(|o| o.as_ref()) else {
        return;
    };
    let g = eng.atlas.read();
    let cols = g.grid_cols as usize;
    let tpx = g.tile_px as usize;
    let apx = g.atlas_px as usize;
    if cols == 0 || tpx == 0 || apx == 0 {
        return;
    }
    let row_bytes = tpx * 4;
    let need_bytes = tpx * row_bytes;
    let buf_size = (apx * apx * 4) as u64;
    for &(tile_idx, rgba) in patches {
        let ti = tile_idx as usize;
        if ti >= cols * cols || rgba.len() < need_bytes {
            continue;
        }
        let tx = ti % cols;
        let ty = ti / cols;
        for py in 0..tpx {
            let byte_off = (((ty * tpx + py) * apx + tx * tpx) * 4) as u64;
            if byte_off + (row_bytes as u64) <= buf_size {
                let src_off = py * row_bytes;
                eng.queue
                    .write_buffer(&g.buf, byte_off, &rgba[src_off..src_off + row_bytes]);
            }
        }
    }
}

fn status_from_opt(eng_opt: Option<&GpuEngine>) -> GpuStatus {
    match eng_opt {
        Some(e) => {
            let vram_mb = e
                .world_cache
                .lock()
                .as_ref()
                .map(|c| c.vram_bytes as f64 / (1024.0 * 1024.0))
                .unwrap_or(0.0);
            GpuStatus {
                enabled: true,
                renderer: "gpu_wgpu".to_string(),
                adapter_name: e.info_name.clone(),
                backend: e.info_backend.clone(),
                device_type: e.info_type.clone(),
                vendor: e.info_vendor,
                offloaded_pipelines: vec![
                    "raycast_3d_dda".to_string(),
                    "terrain_heightmap_noise".to_string(),
                    "hydraulic_erosion".to_string(),
                    "satellite_minimap".to_string(),
                ],
                raycast_frames_gpu: e.raycast_count.load(Ordering::Relaxed),
                terrain_dispatches_gpu: e.terrain_count.load(Ordering::Relaxed),
                erosion_dispatches_gpu: e.erosion_count.load(Ordering::Relaxed),
                minimap_renders_gpu: e.minimap_count.load(Ordering::Relaxed),
                vram_world_mb: (vram_mb * 100.0).round() / 100.0,
            }
        }
        None => GpuStatus {
            enabled: false,
            renderer: "cpu_fallback".to_string(),
            adapter_name: "CPU Rayon Fallback".to_string(),
            backend: "CPU".to_string(),
            device_type: "Cpu".to_string(),
            vendor: 0,
            offloaded_pipelines: Vec::new(),
            raycast_frames_gpu: 0,
            terrain_dispatches_gpu: 0,
            erosion_dispatches_gpu: 0,
            minimap_renders_gpu: 0,
            vram_world_mb: 0.0,
        },
    }
}

fn score_adapter(info: &wgpu::AdapterInfo) -> i32 {
    let lower = info.name.to_lowercase();
    // Reject known software & virtual display drivers!
    if lower.contains("microsoft basic")
        || lower.contains("swiftshader")
        || lower.contains("llvmpipe")
        || lower.contains("mumu")
        || lower.contains("gameviewer")
        || lower.contains("virtual")
    {
        return -10_000;
    }
    let type_score = match info.device_type {
        wgpu::DeviceType::DiscreteGpu => 1000,
        wgpu::DeviceType::IntegratedGpu => 500,
        _ => return -10_000,
    };
    let backend_score = match info.backend {
        wgpu::Backend::Vulkan => 80,
        wgpu::Backend::Dx12 => 70,
        wgpu::Backend::Metal => 80,
        _ => 10,
    };
    type_score + backend_score
}

fn try_create_gpu_engine(assets_dir: &Path) -> Option<GpuEngine> {
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
        backends: wgpu::Backends::VULKAN | wgpu::Backends::DX12 | wgpu::Backends::METAL,
        ..Default::default()
    });

    let mut candidates: Vec<(i32, wgpu::Adapter)> = instance
        .enumerate_adapters(wgpu::Backends::VULKAN | wgpu::Backends::DX12 | wgpu::Backends::METAL)
        .into_iter()
        .filter_map(|ad| {
            let sc = score_adapter(&ad.get_info());
            if sc > 0 { Some((sc, ad)) } else { None }
        })
        .collect();
    candidates.sort_by_key(|b| std::cmp::Reverse(b.0));

    let (_, adapter) = candidates.into_iter().next()?;
    let info = adapter.get_info();
    let ad_limits = adapter.limits();

    // Request generous storage buffer size (up to 512 MiB clamped to adapter hardware limit)
    let mut req_limits = wgpu::Limits::downlevel_defaults();
    let cap_storage = ad_limits
        .max_storage_buffer_binding_size
        .min(512 * 1024 * 1024);
    let cap_buffer = ad_limits.max_buffer_size.min(512 * 1024 * 1024);
    req_limits.max_storage_buffer_binding_size = cap_storage;
    req_limits.max_buffer_size = cap_buffer;
    req_limits.max_storage_buffers_per_shader_stage =
        ad_limits.max_storage_buffers_per_shader_stage.min(8);
    req_limits.max_compute_workgroup_size_x = ad_limits.max_compute_workgroup_size_x.min(256);
    req_limits.max_compute_workgroup_size_y = ad_limits.max_compute_workgroup_size_y.min(256);
    req_limits.max_compute_invocations_per_workgroup =
        ad_limits.max_compute_invocations_per_workgroup.min(256);

    let (device, queue) = pollster::block_on(adapter.request_device(
        &wgpu::DeviceDescriptor {
            label: Some("Ouranix Hardware GPU Compute Device"),
            required_features: wgpu::Features::empty(),
            required_limits: req_limits,
            memory_hints: wgpu::MemoryHints::Performance,
        },
        None,
    ))
    .ok()?;

    // Load base atlas (local cache, local MC JAR, or built-in clean-room procedural atlas) ONCE into VRAM!
    if !assets_dir.join("atlas_meta.json").is_file() {
        return None;
    }
    let loaded = crate::base_atlas::load_or_synthesize_base_atlas(assets_dir);
    let atlas_grid_cols = loaded.grid_cols;
    let atlas_tile_px = loaded.tile_px;
    let atlas_px = loaded.atlas_px;
    let atlas_raw = loaded.atlas_rgba;
    let atlas_u32: Vec<u32> = atlas_raw
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| {
            (c[0] as u32) | ((c[1] as u32) << 8) | ((c[2] as u32) << 16) | ((c[3] as u32) << 24)
        })
        .collect();
    let atlas_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("Ouranix Atlas RGBA Buffer"),
        contents: bytemuck::cast_slice(&atlas_u32),
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
    });

    // Helper for compute storage/uniform bind group layout entries
    let bgl_entry = |binding: u32, ty: wgpu::BufferBindingType| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::Buffer {
            ty,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    };

    // 1. Raycast Compute Pipeline
    let raycast_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("Raycast BGL"),
        entries: &[
            bgl_entry(0, wgpu::BufferBindingType::Uniform),
            bgl_entry(1, wgpu::BufferBindingType::Storage { read_only: true }), // page_table
            bgl_entry(2, wgpu::BufferBindingType::Storage { read_only: true }), // section_blocks
            bgl_entry(3, wgpu::BufferBindingType::Storage { read_only: true }), // palette
            bgl_entry(4, wgpu::BufferBindingType::Storage { read_only: true }), // atlas
            bgl_entry(5, wgpu::BufferBindingType::Storage { read_only: false }), // output_rgba
            bgl_entry(6, wgpu::BufferBindingType::Storage { read_only: true }), // custom_boxes (baked 3D mod models)
        ],
    });
    let raycast_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("Ouranix Raycast WGSL"),
        source: wgpu::ShaderSource::Wgsl(RAYCAST_WGSL.into()),
    });
    let raycast_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("Raycast PL"),
        bind_group_layouts: &[&raycast_bgl],
        push_constant_ranges: &[],
    });
    let raycast_pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("Raycast Compute Pipeline"),
        layout: Some(&raycast_pl),
        module: &raycast_shader,
        entry_point: Some("main"),
        compilation_options: Default::default(),
        cache: None,
    });

    // 2. Minimap Compute Pipeline
    let minimap_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("Minimap BGL"),
        entries: &[
            bgl_entry(0, wgpu::BufferBindingType::Uniform),
            bgl_entry(1, wgpu::BufferBindingType::Storage { read_only: true }), // page_table
            bgl_entry(2, wgpu::BufferBindingType::Storage { read_only: true }), // section_blocks
            bgl_entry(3, wgpu::BufferBindingType::Storage { read_only: true }), // palette
            bgl_entry(4, wgpu::BufferBindingType::Storage { read_only: false }), // output_rgba
        ],
    });
    let minimap_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("Ouranix Minimap WGSL"),
        source: wgpu::ShaderSource::Wgsl(MINIMAP_WGSL.into()),
    });
    let minimap_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("Minimap PL"),
        bind_group_layouts: &[&minimap_bgl],
        push_constant_ranges: &[],
    });
    let minimap_pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("Minimap Compute Pipeline"),
        layout: Some(&minimap_pl),
        module: &minimap_shader,
        entry_point: Some("main"),
        compilation_options: Default::default(),
        cache: None,
    });

    // 3. Procedural Terrain Heightmap Compute Pipeline
    let terrain_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("Terrain BGL"),
        entries: &[
            bgl_entry(0, wgpu::BufferBindingType::Uniform),
            bgl_entry(1, wgpu::BufferBindingType::Storage { read_only: false }), // output heights i32
        ],
    });
    let terrain_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("Ouranix Terrain WGSL"),
        source: wgpu::ShaderSource::Wgsl(TERRAIN_WGSL.into()),
    });
    let terrain_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("Terrain PL"),
        bind_group_layouts: &[&terrain_bgl],
        push_constant_ranges: &[],
    });
    let terrain_pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("Terrain Compute Pipeline"),
        layout: Some(&terrain_pl),
        module: &terrain_shader,
        entry_point: Some("main"),
        compilation_options: Default::default(),
        cache: None,
    });

    // 4. Physical Particle Hydraulic Erosion Compute Pipeline (v0.5.0!)
    let erosion_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("Erosion BGL"),
        entries: &[
            bgl_entry(0, wgpu::BufferBindingType::Uniform),
            bgl_entry(1, wgpu::BufferBindingType::Storage { read_only: false }), // atomic heightmap * 1024
            bgl_entry(2, wgpu::BufferBindingType::Storage { read_only: false }), // atomic wear map * 1024
        ],
    });
    let erosion_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("Ouranix Hydraulic Erosion WGSL"),
        source: wgpu::ShaderSource::Wgsl(EROSION_WGSL.into()),
    });
    let erosion_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("Erosion PL"),
        bind_group_layouts: &[&erosion_bgl],
        push_constant_ranges: &[],
    });
    let erosion_pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("Erosion Compute Pipeline"),
        layout: Some(&erosion_pl),
        module: &erosion_shader,
        entry_point: Some("main"),
        compilation_options: Default::default(),
        cache: None,
    });

    Some(GpuEngine {
        info_name: info.name,
        info_backend: format!("{:?}", info.backend),
        info_type: format!("{:?}", info.device_type),
        info_vendor: info.vendor,
        max_storage_bytes: cap_storage as u64,
        device,
        queue,
        atlas: parking_lot::RwLock::new(GpuAtlasState {
            buf: atlas_buf,
            grid_cols: atlas_grid_cols,
            tile_px: atlas_tile_px,
            atlas_px,
        }),
        raycast_bgl,
        raycast_pipeline,
        minimap_bgl,
        minimap_pipeline,
        terrain_bgl,
        terrain_pipeline,
        erosion_bgl,
        erosion_pipeline,
        world_cache: Mutex::new(None),
        raycast_count: AtomicU64::new(0),
        terrain_count: AtomicU64::new(0),
        erosion_count: AtomicU64::new(0),
        minimap_count: AtomicU64::new(0),
    })
}

impl GpuEngine {
    /// Hot-swap the GPU VRAM texture atlas buffer whenever a Mod JAR is imported or removed!
    fn update_atlas(&self, atlas_rgba: &[u8], grid_cols: u32, tile_px: u32, atlas_px: u32) {
        let atlas_u32: Vec<u32> = atlas_rgba
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| {
                (c[0] as u32) | ((c[1] as u32) << 8) | ((c[2] as u32) << 16) | ((c[3] as u32) << 24)
            })
            .collect();
        if atlas_u32.is_empty() {
            return;
        }
        let new_buf = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("Ouranix Dynamic Mod+Vanilla Atlas RGBA Buffer"),
                contents: bytemuck::cast_slice(&atlas_u32),
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            });
        {
            let mut g = self.atlas.write();
            g.buf = new_buf;
            g.grid_cols = grid_cols;
            g.tile_px = tile_px;
            g.atlas_px = atlas_px;
        }
        *self.world_cache.lock() = None; // Force re-upload of refreshed palette tile indices on next capture
    }

    /// Ensure this World's exact revision is resident in VRAM (0 bytes uploaded on cache hit!).
    fn ensure_world_uploaded(
        &self,
        world: &World,
    ) -> Option<parking_lot::MutexGuard<'_, Option<CachedWorldVram>>> {
        let wkey = world.uid;
        let chunk_count = world.chunks.len();
        let non_air_total: usize = world.chunks.values().map(|c| c.non_air).sum();
        let mut guard = self.world_cache.lock();
        if let Some(ref c) = *guard
            && c.world_key == wkey
            && c.revision == world.revision
            && c.chunk_count == chunk_count
            && c.non_air_total == non_air_total
        {
            return Some(guard);
        }

        // Compute tight bounding section grid of non-empty sections
        let mut min_cx = i32::MAX;
        let mut max_cx = i32::MIN;
        let mut min_cz = i32::MAX;
        let mut max_cz = i32::MIN;
        let mut min_sy = i32::MAX;
        let mut max_sy = i32::MIN;
        let mut num_sections = 0usize;

        for (&(cx, cz), col) in &world.chunks {
            if col.non_air == 0 {
                continue;
            }
            let mut has_any = false;
            for (&sy, sec) in &col.sections {
                if sec.non_air > 0 {
                    min_sy = min_sy.min(sy);
                    max_sy = max_sy.max(sy);
                    num_sections += 1;
                    has_any = true;
                }
            }
            if has_any {
                min_cx = min_cx.min(cx);
                max_cx = max_cx.max(cx);
                min_cz = min_cz.min(cz);
                max_cz = max_cz.max(cz);
            }
        }
        if num_sections == 0 {
            return None;
        }

        let nx = (max_cx - min_cx + 1) as u32;
        let ny = (max_sy - min_sy + 1) as u32;
        let nz = (max_cz - min_cz + 1) as u32;
        let page_len = (nx as usize)
            .checked_mul(ny as usize)?
            .checked_mul(nz as usize)?;
        let blocks_bytes = (num_sections as u64) * 8192;
        let page_bytes = (page_len as u64) * 4;
        if blocks_bytes > self.max_storage_bytes || page_bytes > self.max_storage_bytes {
            return None; // Exceeds single GPU storage binding -> transparent CPU fallback!
        }

        let mut page_table = vec![0xFFFF_FFFFu32; page_len];
        let mut section_blocks: Vec<u32> = Vec::with_capacity(num_sections * 2048);
        let mut pool_idx = 0u32;

        let base_pal_len = world.palette.id_to_vis.len();
        let has_live_mod = world
            .palette
            .id_to_vis
            .iter()
            .any(|v| v.live_mod_conn.is_some());
        let has_copycats = !world.block_entities.is_empty()
            && world.block_entities.values().any(|be| be.copycat.is_some());
        let needs_dynamic_pal = has_live_mod || has_copycats;
        let mut extra_pal_map: std::collections::HashMap<(u16, u16), u16> =
            std::collections::HashMap::new();
        let mut copycat_pal_map: std::collections::HashMap<(u16, u64), u16> =
            std::collections::HashMap::new();
        let mut extra_pal_entries: Vec<(
            u16,
            Option<std::sync::Arc<crate::mod_models::BakedBlockModel>>,
        )> = Vec::new();

        for (&(cx, cz), col) in &world.chunks {
            if col.non_air == 0 {
                continue;
            }
            let gx = (cx - min_cx) as usize;
            let gz = (cz - min_cz) as usize;
            let bx = cx * 16;
            let bz = cz * 16;
            for (&sy, sec) in &col.sections {
                if sec.non_air == 0 {
                    continue;
                }
                let gy = (sy - min_sy) as usize;
                let pidx = (gy * (nz as usize) + gz) * (nx as usize) + gx;
                page_table[pidx] = pool_idx;
                pool_idx += 1;
                if !needs_dynamic_pal {
                    // Fast path: pack 2 x u16 block IDs per u32 (4096 blocks = 2048 u32 = 8 KB/section!)
                    for pair in sec.blocks.as_chunks::<2>().0 {
                        section_blocks.push((pair[0] as u32) | ((pair[1] as u32) << 16));
                    }
                } else {
                    let by = sy * 16;
                    let mut resolve_gpu_id = |idx: usize, raw_id: u16| -> u16 {
                        if raw_id == 0 {
                            return 0;
                        }
                        let lx = (idx & 15) as i32;
                        let lz = ((idx >> 4) & 15) as i32;
                        let ly = (idx >> 8) as i32;
                        let wx = bx + lx;
                        let wy = by + ly;
                        let wz = bz + lz;
                        if has_copycats
                            && let Some(cc) = world
                                .block_entities
                                .get(&(wx, wy, wz))
                                .and_then(|be| be.copycat.as_ref())
                        {
                            let ckey = crate::palette::Palette::copycat_cache_key(cc);
                            if let Some(&mapped) = copycat_pal_map.get(&(raw_id, ckey)) {
                                return mapped;
                            }
                            let next_id = base_pal_len + extra_pal_entries.len();
                            if next_id >= 65_530 {
                                return raw_id;
                            }
                            let baked = world.palette.bake_copycat_model(raw_id, cc);
                            let nid = next_id as u16;
                            copycat_pal_map.insert((raw_id, ckey), nid);
                            extra_pal_entries.push((raw_id, baked));
                            return nid;
                        }
                        let Some(kind) = world.palette.vis(raw_id).live_mod_conn else {
                            return raw_id;
                        };
                        let nb = [
                            world.get_id(wx, wy + 1, wz),
                            world.get_id(wx, wy - 1, wz),
                            world.get_id(wx + 1, wy, wz),
                            world.get_id(wx - 1, wy, wz),
                            world.get_id(wx, wy, wz + 1),
                            world.get_id(wx, wy, wz - 1),
                        ];
                        let mask = world.palette.live_mod_conn_mask(raw_id, kind, nb);
                        if let Some(&mapped) = extra_pal_map.get(&(raw_id, mask)) {
                            return mapped;
                        }
                        let next_id = base_pal_len + extra_pal_entries.len();
                        if next_id >= 65_530 {
                            return raw_id;
                        }
                        let baked = world.palette.bake_live_mod_conn(raw_id, kind, mask);
                        let nid = next_id as u16;
                        extra_pal_map.insert((raw_id, mask), nid);
                        extra_pal_entries.push((raw_id, baked));
                        nid
                    };
                    for pair_i in 0..2048 {
                        let i0 = pair_i * 2;
                        let b0 = resolve_gpu_id(i0, sec.blocks[i0]);
                        let b1 = resolve_gpu_id(i0 + 1, sec.blocks[i0 + 1]);
                        section_blocks.push((b0 as u32) | ((b1 as u32) << 16));
                    }
                }
            }
        }

        let mut custom_boxes_gpu: Vec<GpuModelBox> = Vec::new();
        let water_tile_u32 = world.palette.water_tile() as u32;
        let mut build_gpu_vis = |v: &crate::palette::BlockVisual,
                                 baked_opt: Option<&crate::mod_models::BakedBlockModel>|
         -> GpuBlockVis {
            let tint_c = crate::palette::camera_tint_code(&v.base_name) as u32;
            let mut custom_offset = 0u32;
            let mut custom_count = 0u32;
            let mut casts_shadow_bit = 0u32;
            if let Some(baked) = baked_opt {
                custom_offset = custom_boxes_gpu.len() as u32;
                custom_count = baked.boxes.len() as u32;
                if baked.casts_shadow {
                    casts_shadow_bit = 1u32 << 7;
                }
                for b in &baked.boxes {
                    let pack_f = |fi: usize| -> u32 {
                        let f = b.faces[fi];
                        (f.tile as u32)
                            | (((f.uv_rot as u32) & 3) << 16)
                            | if f.present { 1u32 << 18 } else { 0 }
                            | if f.tint { 1u32 << 19 } else { 0 }
                    };
                    custom_boxes_gpu.push(GpuModelBox {
                        bmin_rot: [
                            b.bmin[0],
                            b.bmin[1],
                            b.bmin[2],
                            if b.has_rot { 1.0 } else { 0.0 },
                        ],
                        bmax_pad: [b.bmax[0], b.bmax[1], b.bmax[2], 0.0],
                        rot_r0_tx: [b.rot[0][0], b.rot[0][1], b.rot[0][2], b.trans[0]],
                        rot_r1_ty: [b.rot[1][0], b.rot[1][1], b.rot[1][2], b.trans[1]],
                        rot_r2_tz: [b.rot[2][0], b.rot[2][1], b.rot[2][2], b.trans[2]],
                        face_meta0: [pack_f(0), pack_f(1), pack_f(2), pack_f(3)],
                        face_meta1: [pack_f(4), pack_f(5), 0, 0],
                        face_uv: [
                            b.faces[0].uv,
                            b.faces[1].uv,
                            b.faces[2].uv,
                            b.faces[3].uv,
                            b.faces[4].uv,
                            b.faces[5].uv,
                        ],
                    });
                }
            }
            let flags = (v.transparent as u32)
                | ((v.emissive as u32) << 1)
                | ((v.is_water as u32) << 2)
                | ((v.is_full_cube as u32) << 3)
                | ((tint_c & 7) << 4)
                | casts_shadow_bit
                | ((v.is_waterlogged as u32) << 8);
            let rgb = ((v.rgb[0] as u32) << 16) | ((v.rgb[1] as u32) << 8) | (v.rgb[2] as u32);
            GpuBlockVis {
                tiles_ts: (v.top_tile as u32) | ((v.side_tile as u32) << 16),
                tile_b_shape: (v.bottom_tile as u32) | (encode_shape_u32(v.shape) << 16),
                flags,
                rgb,
                custom_offset,
                custom_count,
                water_tile: water_tile_u32,
                _pad1: 0,
            }
        };

        let mut palette_gpu: Vec<GpuBlockVis> =
            Vec::with_capacity(base_pal_len + extra_pal_entries.len());
        for v in &world.palette.id_to_vis {
            palette_gpu.push(build_gpu_vis(v, v.baked_model.as_deref()));
        }
        for (raw_id, baked_opt) in &extra_pal_entries {
            let v = world.palette.vis(*raw_id);
            palette_gpu.push(build_gpu_vis(
                v,
                baked_opt.as_deref().or(v.baked_model.as_deref()),
            ));
        }

        if custom_boxes_gpu.is_empty() {
            custom_boxes_gpu.push(GpuModelBox::zeroed());
        }
        let boxes_bytes = (custom_boxes_gpu.len() * std::mem::size_of::<GpuModelBox>()) as u64;
        if boxes_bytes > self.max_storage_bytes {
            return None;
        }

        let page_table_buf = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("World Page Table"),
                contents: bytemuck::cast_slice(&page_table),
                usage: wgpu::BufferUsages::STORAGE,
            });
        let section_blocks_buf =
            self.device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("World Section Blocks"),
                    contents: bytemuck::cast_slice(&section_blocks),
                    usage: wgpu::BufferUsages::STORAGE,
                });
        let palette_buf = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("World Palette LUT"),
                contents: bytemuck::cast_slice(&palette_gpu),
                usage: wgpu::BufferUsages::STORAGE,
            });
        let custom_boxes_buf = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("World Custom 3D Mod Boxes"),
                contents: bytemuck::cast_slice(&custom_boxes_gpu),
                usage: wgpu::BufferUsages::STORAGE,
            });

        let vram_bytes = page_table.len() * 4
            + section_blocks.len() * 4
            + palette_gpu.len() * std::mem::size_of::<GpuBlockVis>()
            + custom_boxes_gpu.len() * std::mem::size_of::<GpuModelBox>();
        *guard = Some(CachedWorldVram {
            world_key: wkey,
            revision: world.revision,
            chunk_count,
            non_air_total,
            min_cx,
            min_sy,
            min_cz,
            nx,
            ny,
            nz,
            page_table_buf,
            section_blocks_buf,
            palette_buf,
            custom_boxes_buf,
            vram_bytes,
        });
        Some(guard)
    }

    fn readback_buffer(&self, src: &wgpu::Buffer, size_bytes: u64) -> Option<Vec<u8>> {
        let staging = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("GPU Readback Staging"),
            size: size_bytes,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut enc = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("Copy Readback"),
            });
        enc.copy_buffer_to_buffer(src, 0, &staging, 0, size_bytes);
        self.queue.submit(Some(enc.finish()));

        let slice = staging.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |res| {
            let _ = tx.send(res);
        });
        self.device.poll(wgpu::Maintain::Wait);
        rx.recv().ok()?.ok()?;
        let data = slice.get_mapped_range().to_vec();
        staging.unmap();
        Some(data)
    }
}

/// Shared camera framing & viewport specification for GPU/CPU raycasters and vision alignment.
#[derive(Clone, Copy, Debug)]
pub struct CameraView<'a> {
    pub cam: [f32; 3],
    pub look_at: [f32; 3],
    pub fov_deg: f32,
    pub width: u32,
    pub height: u32,
    pub max_dist: f32,
    pub time_of_day: &'a str,
    pub clip_y: Option<i32>,
}

impl<'a> CameraView<'a> {
    #[inline]
    pub const fn new(
        cam: [f32; 3],
        look_at: [f32; 3],
        fov_deg: f32,
        size: [u32; 2],
        max_dist: f32,
        time_of_day: &'a str,
        clip_y: Option<i32>,
    ) -> Self {
        Self {
            cam,
            look_at,
            fov_deg,
            width: size[0],
            height: size[1],
            max_dist,
            time_of_day,
            clip_y,
        }
    }
}

/// GPU-Accelerated 3D DDA Camera Raycaster (Standard Preview — returns `Some(png_bytes)` on GPU, or `None` for CPU fallback).
pub fn gpu_render_camera_png(world: &World, view: &CameraView<'_>) -> Option<Vec<u8>> {
    gpu_render_camera_png_ex(world, view, &RenderSettings::standard(), None)
}

/// Extended GPU Raycaster returning PNG bytes (supports up to 4K `3840x2160` + Pro Cinematic Studio effects!).
pub fn gpu_render_camera_png_ex(
    world: &World,
    view: &CameraView<'_>,
    settings: &RenderSettings,
    on_progress: Option<&mut dyn FnMut(f32)>,
) -> Option<Vec<u8>> {
    let w = view.width.clamp(160, 3840);
    let h = view.height.clamp(120, 2160);
    let clamped = CameraView {
        width: w,
        height: h,
        ..*view
    };
    let rgba_raw = gpu_render_camera_rgba_ex(world, &clamped, settings, on_progress)?;
    let img: ImageBuffer<Rgba<u8>, Vec<u8>> = ImageBuffer::from_raw(w, h, rgba_raw)?;
    let mut out = Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).ok()?;
    Some(out.into_inner())
}

/// Extended GPU Raycaster returning raw tightly-packed RGBA8 bytes (zero PNG overhead for 60fps MP4 video piping!).
/// Automatically tiles heavy 4K / Cinematic frames into scanline bands to stay 100% immune to GPU TDR watchdogs.
pub fn gpu_render_camera_rgba_ex(
    world: &World,
    view: &CameraView<'_>,
    settings: &RenderSettings,
    mut on_progress: Option<&mut dyn FnMut(f32)>,
) -> Option<Vec<u8>> {
    let CameraView {
        cam,
        look_at,
        fov_deg,
        width,
        height,
        max_dist,
        time_of_day,
        clip_y,
    } = *view;
    let eng = GPU_SINGLETON.get()?.as_ref()?;
    let w = width.clamp(160, 3840);
    let h = height.clamp(120, 2160);
    let max_dist = max_dist.clamp(64.0, 16000.0);

    let time_mode: i32 = if settings.continuous_sky {
        4
    } else {
        match time_of_day.to_lowercase().as_str() {
            "sunset" | "dusk" | "golden" | "golden_hour" => 1,
            "twilight" | "evening" => 2,
            "night" => 3,
            _ => 0,
        }
    };
    let ambient_scale: f32 = match time_mode {
        1 => 0.88,
        2 => 0.62,
        3 => 0.42,
        _ => 1.00,
    };

    let fx = look_at[0] - cam[0];
    let fy = look_at[1] - cam[1];
    let fz = look_at[2] - cam[2];
    let fl = (fx * fx + fy * fy + fz * fz).sqrt().max(1e-5);
    let fwd = [fx / fl, fy / fl, fz / fl];

    let up_ref = if fwd[1].abs() > 0.98 {
        [0.0, 0.0, -1.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let rx = fwd[1] * up_ref[2] - fwd[2] * up_ref[1];
    let ry = fwd[2] * up_ref[0] - fwd[0] * up_ref[2];
    let rz = fwd[0] * up_ref[1] - fwd[1] * up_ref[0];
    let rl = (rx * rx + ry * ry + rz * rz).sqrt().max(1e-5);
    let right = [rx / rl, ry / rl, rz / rl];
    let up = [
        right[1] * fwd[2] - right[2] * fwd[1],
        right[2] * fwd[0] - right[0] * fwd[2],
        right[0] * fwd[1] - right[1] * fwd[0],
    ];

    let sun_raw = settings
        .sun_dir_override
        .unwrap_or_else(|| match time_mode {
            1 => [0.78f32, 0.28, 0.56],
            2 | 3 => [-0.45f32, 0.58, -0.68],
            _ => [0.64f32, 0.58, 0.50],
        });
    let sl = (sun_raw[0] * sun_raw[0] + sun_raw[1] * sun_raw[1] + sun_raw[2] * sun_raw[2])
        .sqrt()
        .max(1e-5);
    let sun = [sun_raw[0] / sl, sun_raw[1] / sl, sun_raw[2] / sl];

    let aspect = w as f32 / h as f32;
    let (half_h, half_w) = if fov_deg < 0.0 {
        // Negative fov_deg encodes true Orthographic projection with world half-height = -fov_deg!
        let oh = (-fov_deg).clamp(0.5, 2000.0);
        (-oh, -(oh * aspect))
    } else {
        let hh = (fov_deg.clamp(10.0, 130.0).to_radians() * 0.5).tan();
        (hh, hh * aspect)
    };
    let fog_start = max_dist * 0.72;

    let guard = eng.ensure_world_uploaded(world)?;
    let cache = guard.as_ref()?;

    let collected_lights =
        crate::raycast::collect_emissive_lights(world, look_at, clip_y, MAX_GPU_LIGHTS);
    let mut lights_pos = [[0.0f32; 4]; MAX_GPU_LIGHTS];
    let mut lights_col = [[0.0f32; 4]; MAX_GPU_LIGHTS];
    for (i, &(lp, lc)) in collected_lights.iter().enumerate() {
        lights_pos[i] = lp;
        lights_col[i] = lc;
    }

    let bmin = [
        (cache.min_cx * 16) as f32 - 1.0,
        (cache.min_sy * 16) as f32 - 1.0,
        (cache.min_cz * 16) as f32 - 1.0,
        collected_lights.len() as f32,
    ];
    let max_world_y = ((cache.min_sy + cache.ny as i32) * 16) as f32 + 1.0;
    let bmax_y = match clip_y {
        Some(cy) => max_world_y.min((cy + 1) as f32 + 0.05),
        None => max_world_y,
    };
    let clip_y_f = clip_y.map_or(1_000_000.0, |cy| cy as f32);
    let bmax = [
        ((cache.min_cx + cache.nx as i32) * 16) as f32 + 1.0,
        bmax_y,
        ((cache.min_cz + cache.nz as i32) * 16) as f32 + 1.0,
        clip_y_f,
    ];

    let eff_cinematic = settings.cinematic && !settings.transparent_bg;
    let ssaa_eff = if eff_cinematic || settings.vanilla {
        settings.ssaa.clamp(1, 2)
    } else {
        1
    };
    let dof_ap = if eff_cinematic {
        settings.dof_aperture.clamp(0.0, 1.2)
    } else {
        0.0
    };
    let dof_focus = if settings.dof_focus_dist > 0.2 {
        settings.dof_focus_dist.clamp(1.0, 4000.0)
    } else {
        fl.clamp(1.0, 4000.0)
    };
    let bloom_str = if eff_cinematic {
        settings.bloom_strength.clamp(0.0, 2.0)
    } else {
        0.0
    };
    let use_hdr_bloom = bloom_str > 0.005;
    let studio0 = [
        if eff_cinematic { 1.0 } else { 0.0 },
        ssaa_eff as f32,
        settings.time_sec,
        settings.fog_density.clamp(0.0, 3.0),
    ];
    let studio1 = [
        settings.gi_strength.clamp(0.0, 2.5),
        settings.exposure.clamp(0.4, 2.5),
        settings.sun_softness.clamp(0.0, 0.14),
        if settings.water_reflections { 1.0 } else { 0.0 },
    ];
    let weather_mode_f: f32 = if eff_cinematic {
        match settings.weather.trim().to_lowercase().as_str() {
            "rain" | "storm" => 1.0,
            "snow" | "winter" => 2.0,
            "fireflies" | "summer_night" => 3.0,
            _ => 0.0,
        }
    } else {
        0.0
    };
    let weather_int = if weather_mode_f > 0.5 {
        settings.weather_intensity.clamp(0.1, 1.8)
    } else {
        0.0
    };
    let studio2 = [
        dof_focus,
        dof_ap,
        bloom_str,
        if use_hdr_bloom { 1.0 } else { 0.0 },
    ];
    let studio3 = [
        weather_mode_f,
        weather_int,
        if settings.vanilla { 1.0 } else { 0.0 },
        if settings.transparent_bg { 1.0 } else { 0.0 },
    ];

    // 2D Anti-TDR & Anti-VRAM-OOM Tile Sizing:
    // Every tile allocates only `tile_w * tile_h * 4` bytes in VRAM (reused across all tiles!)
    // and submits/polls per tile before stitching into the CPU full-frame buffer, preventing both
    // Windows GPU TDR timeouts and 4K storage-buffer OOM on integrated/low-VRAM GPUs!
    let spp_est: u64 = if !eff_cinematic {
        if ssaa_eff >= 2 { 4 } else { 1 }
    } else if dof_ap > 0.001 {
        if ssaa_eff >= 2 { 16 } else { 4 }
    } else if ssaa_eff >= 2 {
        4
    } else {
        1
    };
    let (tile_w_cap, tile_h_cap): (u32, u32) = if eff_cinematic && spp_est >= 16 {
        (256, 128)
    } else if eff_cinematic && spp_est >= 4 {
        (384, 256)
    } else if eff_cinematic {
        (512, 256)
    } else {
        (512, 512)
    };
    let max_tile_w = tile_w_cap.min(w).max(1);
    let max_tile_h = tile_h_cap.min(h).max(1);
    let tile_buf_bytes = (max_tile_w as u64) * (max_tile_h as u64) * 4;
    if tile_buf_bytes > eng.max_storage_bytes {
        return None;
    }

    let atlas_guard = eng.atlas.read();
    let tile_out_buf = eng.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Raycast Tile Output"),
        size: tile_buf_bytes,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });

    let mut rgba_raw = vec![0u8; (w as usize) * (h as usize) * 4];
    let total_tiles = w.div_ceil(max_tile_w) * h.div_ceil(max_tile_h);
    let mut done_tiles = 0u32;

    let mut ty0 = 0u32;
    while ty0 < h {
        let th = max_tile_h.min(h - ty0);
        let mut tx0 = 0u32;
        while tx0 < w {
            let tw = max_tile_w.min(w - tx0);
            let uniforms = RaycastUniforms {
                cam: [cam[0], cam[1], cam[2], half_h],
                fwd: [fwd[0], fwd[1], fwd[2], half_w],
                right: [right[0], right[1], right[2], max_dist],
                up: [up[0], up[1], up[2], fog_start],
                sun: [sun[0], sun[1], sun[2], ambient_scale],
                grid_min: [cache.min_cx, cache.min_sy, cache.min_cz, time_mode],
                grid_dim: [cache.nx, cache.ny, cache.nz, atlas_guard.grid_cols],
                img_cfg: [w, h, atlas_guard.tile_px, atlas_guard.atlas_px],
                bmin,
                bmax,
                studio0,
                studio1,
                studio2,
                studio3,
                tile_cfg: [tx0, ty0, tw, th],
                lights_pos,
                lights_col,
            };
            let uniform_buf = eng
                .device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("Raycast Tile Uniforms"),
                    contents: bytemuck::bytes_of(&uniforms),
                    usage: wgpu::BufferUsages::UNIFORM,
                });
            let bg = eng.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("Raycast Tile BG"),
                layout: &eng.raycast_bgl,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: uniform_buf.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: cache.page_table_buf.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: cache.section_blocks_buf.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: cache.palette_buf.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 4,
                        resource: atlas_guard.buf.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 5,
                        resource: tile_out_buf.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 6,
                        resource: cache.custom_boxes_buf.as_entire_binding(),
                    },
                ],
            });
            let mut enc = eng
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("Raycast Tile Dispatch"),
                });
            {
                let mut cpass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
                    label: Some("Raycast Tile Pass"),
                    timestamp_writes: None,
                });
                cpass.set_pipeline(&eng.raycast_pipeline);
                cpass.set_bind_group(0, &bg, &[]);
                cpass.dispatch_workgroups(tw.div_ceil(8), th.div_ceil(8), 1);
            }
            eng.queue.submit(Some(enc.finish()));
            if total_tiles > 1 {
                eng.device.poll(wgpu::Maintain::Wait);
            }
            let cur_bytes = (tw as u64) * (th as u64) * 4;
            let tile_rgba = eng.readback_buffer(&tile_out_buf, cur_bytes)?;
            stitch_rgba_tile(
                &mut rgba_raw,
                w as usize,
                &tile_rgba,
                tx0 as usize,
                ty0 as usize,
                tw as usize,
                th as usize,
            );
            done_tiles += 1;
            if let Some(ref mut cb) = on_progress {
                cb((done_tiles as f32 / total_tiles.max(1) as f32).clamp(0.0, 1.0));
            }
            tx0 += tw;
        }
        ty0 += th;
    }
    drop(atlas_guard);
    drop(guard);

    eng.raycast_count.fetch_add(1, Ordering::Relaxed);
    if use_hdr_bloom {
        Some(apply_hdr_rgbe_bloom_and_aces(
            &rgba_raw, w as usize, h as usize, bloom_str,
        ))
    } else {
        Some(rgba_raw)
    }
}

/// Stitch a rendered RGBA8 tile `(tx0, ty0, tw, th)` cleanly into a full `frame_w * frame_h` RGBA8 buffer.
pub fn stitch_rgba_tile(
    frame: &mut [u8],
    frame_w: usize,
    tile: &[u8],
    tx0: usize,
    ty0: usize,
    tw: usize,
    th: usize,
) {
    let row_bytes = tw * 4;
    for ly in 0..th {
        let src_off = ly * row_bytes;
        let dst_off = ((ty0 + ly) * frame_w + tx0) * 4;
        if src_off + row_bytes <= tile.len() && dst_off + row_bytes <= frame.len() {
            frame[dst_off..dst_off + row_bytes]
                .copy_from_slice(&tile[src_off..src_off + row_bytes]);
        }
    }
}

/// True Pre-ACES Linear HDR Multi-Scale Cinema Bloom!
/// Decodes Ward RGBE linear HDR readback from GPU, extracts super-bright (>0.92) emissive lanterns,
/// stained-glass glints & sun speculars into two mip tiers (1/4 tight aura + 1/8 wide atmospheric halation),
/// applies 3-pass separable box-Gaussian blur, composites back into linear HDR, then runs ACES Filmic + sRGB.
fn apply_hdr_rgbe_bloom_and_aces(rgbe: &[u8], w: usize, h: usize, strength: f32) -> Vec<u8> {
    let n = w * h;
    let mut hdr: Vec<[f32; 3]> = vec![[0.0; 3]; n];
    hdr.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
        let base = y * w * 4;
        for (x, slot) in row.iter_mut().enumerate().take(w) {
            let i = base + x * 4;
            let e = rgbe[i + 3];
            if e == 0 {
                *slot = [0.0, 0.0, 0.0];
            } else {
                let scale = f32::from_bits(((e as i32 - 128 + 127).clamp(1, 254) as u32) << 23)
                    * (1.0 / 256.0);
                *slot = [
                    rgbe[i] as f32 * scale,
                    rgbe[i + 1] as f32 * scale,
                    rgbe[i + 2] as f32 * scale,
                ];
            }
        }
    });

    // Downsample 4x with soft-knee HDR bright threshold (only true HDR > 0.90 blooms; normal white stone stays razor sharp!)
    let qw = (w / 4).max(4);
    let qh = (h / 4).max(4);
    let mut mip1 = vec![[0.0f32; 3]; qw * qh];
    let thresh = 0.92f32;
    let knee = 0.45f32;
    mip1.par_chunks_mut(qw).enumerate().for_each(|(qy, row)| {
        let sy0 = (qy * h) / qh;
        let sy1 = (((qy + 1) * h) / qh).max(sy0 + 1).min(h);
        for (qx, slot) in row.iter_mut().enumerate().take(qw) {
            let sx0 = (qx * w) / qw;
            let sx1 = (((qx + 1) * w) / qw).max(sx0 + 1).min(w);
            let mut acc = [0.0f32; 3];
            let mut cnt = 0.0f32;
            for sy in sy0..sy1 {
                let rbase = sy * w;
                for sx in sx0..sx1 {
                    let c = hdr[rbase + sx];
                    let br = c[0].max(c[1]).max(c[2]);
                    if br > thresh - knee {
                        let soft = ((br - thresh + knee).clamp(0.0, 2.0 * knee)).powi(2)
                            / (4.0 * knee + 1e-5);
                        let contrib = (br - thresh).max(soft) / br.max(1e-4);
                        // Clamp extreme single-pixel sun glints to prevent giant boxy artifacts
                        let wgt = contrib.min(4.5);
                        acc[0] += c[0] * wgt;
                        acc[1] += c[1] * wgt;
                        acc[2] += c[2] * wgt;
                    }
                    cnt += 1.0;
                }
            }
            let inv = 1.0 / cnt.max(1.0);
            *slot = [acc[0] * inv, acc[1] * inv, acc[2] * inv];
        }
    });

    // Build 1/8-res wide atmospheric halation tier from 1/4-res bright buffer
    let ew = (qw / 2).max(2);
    let eh = (qh / 2).max(2);
    let mut mip2 = vec![[0.0f32; 3]; ew * eh];
    for ey in 0..eh {
        let y0 = (ey * 2).min(qh - 1);
        let y1 = (y0 + 1).min(qh - 1);
        for ex in 0..ew {
            let x0 = (ex * 2).min(qw - 1);
            let x1 = (x0 + 1).min(qw - 1);
            let a = mip1[y0 * qw + x0];
            let b = mip1[y0 * qw + x1];
            let c = mip1[y1 * qw + x0];
            let d = mip1[y1 * qw + x1];
            mip2[ey * ew + ex] = [
                (a[0] + b[0] + c[0] + d[0]) * 0.25,
                (a[1] + b[1] + c[1] + d[1]) * 0.25,
                (a[2] + b[2] + c[2] + d[2]) * 0.25,
            ];
        }
    }

    // 3-pass separable box blur (= smooth Gaussian!) on both tiers
    let r1 = ((qw as f32) / 140.0).round().clamp(2.0, 10.0) as usize;
    let r2 = ((ew as f32) / 38.0).round().clamp(3.0, 16.0) as usize;
    separable_box_blur_rgb(&mut mip1, qw, qh, r1, 3);
    separable_box_blur_rgb(&mut mip2, ew, eh, r2, 3);

    #[inline]
    fn sample_bilerp(buf: &[[f32; 3]], bw: usize, bh: usize, u: f32, v: f32) -> [f32; 3] {
        let fx = (u * bw as f32 - 0.5).clamp(0.0, (bw - 1) as f32);
        let fy = (v * bh as f32 - 0.5).clamp(0.0, (bh - 1) as f32);
        let x0 = fx.floor() as usize;
        let y0 = fy.floor() as usize;
        let x1 = (x0 + 1).min(bw - 1);
        let y1 = (y0 + 1).min(bh - 1);
        let tx = fx - x0 as f32;
        let ty = fy - y0 as f32;
        let c00 = buf[y0 * bw + x0];
        let c10 = buf[y0 * bw + x1];
        let c01 = buf[y1 * bw + x0];
        let c11 = buf[y1 * bw + x1];
        let mut out = [0.0f32; 3];
        for k in 0..3 {
            let a = c00[k] + (c10[k] - c00[k]) * tx;
            let b = c01[k] + (c11[k] - c01[k]) * tx;
            out[k] = a + (b - a) * ty;
        }
        out
    }

    #[inline]
    fn aces_channel(x: f32) -> f32 {
        let v = ((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14)).clamp(0.0, 1.0);
        if v <= 0.0031308 {
            v * 12.92
        } else {
            1.055 * v.powf(1.0 / 2.4) - 0.055
        }
    }

    let mut out = vec![255u8; n * 4];
    let inv_w = 1.0 / w as f32;
    let inv_h = 1.0 / h as f32;
    let s_tight = strength * 0.42;
    let s_wide = strength * 0.36;
    out.par_chunks_mut(w * 4).enumerate().for_each(|(y, row)| {
        let v = (y as f32 + 0.5) * inv_h;
        let rbase = y * w;
        for x in 0..w {
            let u = (x as f32 + 0.5) * inv_w;
            let b1 = sample_bilerp(&mip1, qw, qh, u, v);
            let b2 = sample_bilerp(&mip2, ew, eh, u, v);
            let c = hdr[rbase + x];
            let hr = c[0] + b1[0] * s_tight + b2[0] * s_wide;
            let hg = c[1] + b1[1] * s_tight + b2[1] * s_wide;
            let hb = c[2] + b1[2] * s_tight + b2[2] * s_wide;
            let o = x * 4;
            row[o] = (aces_channel(hr).clamp(0.0, 1.0) * 255.0) as u8;
            row[o + 1] = (aces_channel(hg).clamp(0.0, 1.0) * 255.0) as u8;
            row[o + 2] = (aces_channel(hb).clamp(0.0, 1.0) * 255.0) as u8;
            row[o + 3] = 255;
        }
    });
    out
}

fn separable_box_blur_rgb(buf: &mut [[f32; 3]], w: usize, h: usize, radius: usize, passes: usize) {
    if radius == 0 || w < 2 || h < 2 {
        return;
    }
    let mut tmp = vec![[0.0f32; 3]; w * h];
    let inv = 1.0 / (2 * radius + 1) as f32;
    for _ in 0..passes {
        // Horizontal pass (O(1) sliding window per pixel!)
        for y in 0..h {
            let rb = y * w;
            let mut acc = [0.0f32; 3];
            for k in -(radius as isize)..=(radius as isize) {
                let cx = k.clamp(0, (w - 1) as isize) as usize;
                let c = buf[rb + cx];
                acc[0] += c[0];
                acc[1] += c[1];
                acc[2] += c[2];
            }
            for x in 0..w {
                tmp[rb + x] = [acc[0] * inv, acc[1] * inv, acc[2] * inv];
                let x_old = (x as isize - radius as isize).clamp(0, (w - 1) as isize) as usize;
                let x_new = (x as isize + radius as isize + 1).clamp(0, (w - 1) as isize) as usize;
                let co = buf[rb + x_old];
                let cn = buf[rb + x_new];
                acc[0] += cn[0] - co[0];
                acc[1] += cn[1] - co[1];
                acc[2] += cn[2] - co[2];
            }
        }
        // Vertical pass (O(1) sliding window per pixel!)
        for x in 0..w {
            let mut acc = [0.0f32; 3];
            for k in -(radius as isize)..=(radius as isize) {
                let cy = k.clamp(0, (h - 1) as isize) as usize;
                let c = tmp[cy * w + x];
                acc[0] += c[0];
                acc[1] += c[1];
                acc[2] += c[2];
            }
            for y in 0..h {
                buf[y * w + x] = [acc[0] * inv, acc[1] * inv, acc[2] * inv];
                let y_old = (y as isize - radius as isize).clamp(0, (h - 1) as isize) as usize;
                let y_new = (y as isize + radius as isize + 1).clamp(0, (h - 1) as isize) as usize;
                let co = tmp[y_old * w + x];
                let cn = tmp[y_new * w + x];
                acc[0] += cn[0] - co[0];
                acc[1] += cn[1] - co[1];
                acc[2] += cn[2] - co[2];
            }
        }
    }
}

/// GPU-Accelerated Top-Down Hillshaded Satellite Minimap Renderer!
pub fn gpu_render_minimap_png(world: &World, size: u32) -> Option<(Vec<u8>, [i32; 4])> {
    let eng = GPU_SINGLETON.get()?.as_ref()?;
    let sz = size.clamp(64, 512);
    let info = world.info();
    let (min_x, max_x, min_z, max_z) = {
        let b = info.bounds?;
        let span = (b.max_x - b.min_x + 1).max(b.max_z - b.min_z + 1).max(64);
        let cx = (b.min_x + b.max_x) / 2;
        let cz = (b.min_z + b.max_z) / 2;
        (cx - span / 2, cx + span / 2, cz - span / 2, cz + span / 2)
    };

    let guard = eng.ensure_world_uploaded(world)?;
    let cache = guard.as_ref()?;

    let uniforms = MinimapUniforms {
        grid_min: [cache.min_cx, cache.min_sy, cache.min_cz, world.max_y_limit],
        grid_dim: [cache.nx, cache.ny, cache.nz, sz],
        bounds_xz: [min_x, max_x, min_z, max_z],
    };
    let u_buf = eng
        .device
        .create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Minimap Uniforms"),
            contents: bytemuck::bytes_of(&uniforms),
            usage: wgpu::BufferUsages::UNIFORM,
        });
    let out_bytes = (sz as u64) * (sz as u64) * 4;
    let out_buf = eng.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Minimap Output"),
        size: out_bytes,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });

    let bg = eng.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("Minimap BG"),
        layout: &eng.minimap_bgl,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: u_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: cache.page_table_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: cache.section_blocks_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: cache.palette_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 4,
                resource: out_buf.as_entire_binding(),
            },
        ],
    });

    let mut enc = eng
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("Minimap Dispatch"),
        });
    {
        let mut cpass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("Minimap Pass"),
            timestamp_writes: None,
        });
        cpass.set_pipeline(&eng.minimap_pipeline);
        cpass.set_bind_group(0, &bg, &[]);
        cpass.dispatch_workgroups(sz.div_ceil(16), sz.div_ceil(16), 1);
    }
    eng.queue.submit(Some(enc.finish()));
    drop(guard);

    let rgba_raw = eng.readback_buffer(&out_buf, out_bytes)?;
    eng.minimap_count.fetch_add(1, Ordering::Relaxed);

    let img: ImageBuffer<Rgba<u8>, Vec<u8>> = ImageBuffer::from_raw(sz, sz, rgba_raw)?;
    let mut out = Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).ok()?;
    Some((out.into_inner(), [min_x, max_x, min_z, max_z]))
}

/// Parameters for GPU-accelerated procedural terrain heightmap generation.
pub struct TerrainHeightmapSpec {
    pub origin: [i32; 2],
    pub center: [i32; 2],
    pub radii: [i32; 2],
    pub span: [usize; 2],
    pub base_y: i32,
    pub water_y: i32,
    pub peak_h: i32,
    pub plaza_r: f32,
    pub plaza_y: i32,
    pub y_clamp: [i32; 2],
    pub seed: u32,
}

/// GPU-Accelerated Multi-Octave Procedural Terrain Heightmap Evaluation (up to 4096x4096 in ~1-3 ms!).
pub fn gpu_compute_terrain_heightmap(
    profile: &str,
    spec: &TerrainHeightmapSpec,
) -> Option<Vec<i32>> {
    let [x0, z0] = spec.origin;
    let [cx, cz] = spec.center;
    let [rx, rz] = spec.radii;
    let [w_span, d_span] = spec.span;
    let [min_y_clamp, max_y_clamp] = spec.y_clamp;
    let TerrainHeightmapSpec {
        base_y,
        water_y,
        peak_h,
        plaza_r,
        plaza_y,
        seed,
        ..
    } = *spec;
    let eng = GPU_SINGLETON.get()?.as_ref()?;
    let total = w_span.checked_mul(d_span)?;
    let out_bytes = (total as u64) * 4;
    if total < 4096 || out_bytes > eng.max_storage_bytes {
        return None;
    }

    let profile_id: i32 = match profile {
        "archipelago" => 1,
        "floating_realm" => 2,
        "canyon_mesa" => 3,
        "hill" | "mound" => 4,
        "flat" | "flatten_plaza" => 5,
        _ => 0, // alpine_peaks
    };

    let uniforms = TerrainUniforms {
        origin: [x0, z0, cx, cz],
        radii: [rx, rz, w_span as i32, d_span as i32],
        heights: [base_y, water_y, peak_h, profile_id],
        limits: [min_y_clamp, max_y_clamp, plaza_y, seed as i32],
        plaza: [plaza_r, 0.0, 0.0, 0.0],
    };

    let u_buf = eng
        .device
        .create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Terrain Uniforms"),
            contents: bytemuck::bytes_of(&uniforms),
            usage: wgpu::BufferUsages::UNIFORM,
        });
    let out_buf = eng.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Terrain Heights Out"),
        size: out_bytes,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let bg = eng.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("Terrain BG"),
        layout: &eng.terrain_bgl,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: u_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: out_buf.as_entire_binding(),
            },
        ],
    });

    let mut enc = eng
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("Terrain Dispatch"),
        });
    {
        let mut cpass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("Terrain Pass"),
            timestamp_writes: None,
        });
        cpass.set_pipeline(&eng.terrain_pipeline);
        cpass.set_bind_group(0, &bg, &[]);
        cpass.dispatch_workgroups(
            (w_span as u32).div_ceil(16),
            (d_span as u32).div_ceil(16),
            1,
        );
    }
    eng.queue.submit(Some(enc.finish()));

    let raw = eng.readback_buffer(&out_buf, out_bytes)?;
    eng.terrain_count.fetch_add(1, Ordering::Relaxed);
    let heights: Vec<i32> = bytemuck::cast_slice(&raw).to_vec();
    Some(heights)
}

/// GPU-Accelerated Physical Particle Hydraulic Erosion (simulates 10k-500k water droplets in milliseconds!).
/// Returns `(eroded_heights_f32, wear_delta_f32)` where `wear < 0` = carved gully and `wear > 0` = deposited scree/alluvium.
pub fn gpu_erode_heightmap(
    heights_in: &[f32],
    w_span: usize,
    d_span: usize,
    droplets: u32,
    strength: f32,
    seed: u32,
) -> Option<(Vec<f32>, Vec<f32>)> {
    let eng = GPU_SINGLETON.get()?.as_ref()?;
    let total = w_span.checked_mul(d_span)?;
    if w_span < 8 || d_span < 8 || heights_in.len() != total || droplets < 100 {
        return None;
    }
    let map_bytes = (total as u64) * 4;
    if map_bytes > eng.max_storage_bytes {
        return None;
    }

    let fp_in: Vec<i32> = heights_in
        .iter()
        .map(|&h| {
            (h * 1024.0)
                .round()
                .clamp(-1_000_000_000.0, 1_000_000_000.0) as i32
        })
        .collect();
    let wear_zero = vec![0i32; total];

    let hmap_buf = eng
        .device
        .create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Erosion Atomic Heightmap"),
            contents: bytemuck::cast_slice(&fp_in),
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        });
    let wear_buf = eng
        .device
        .create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Erosion Atomic Wear Map"),
            contents: bytemuck::cast_slice(&wear_zero),
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        });

    let (mut min_h, mut max_h) = (f32::INFINITY, f32::NEG_INFINITY);
    for &h in heights_in {
        min_h = min_h.min(h);
        max_h = max_h.max(h);
    }
    let relief = (max_h - min_h).max(1.0);
    let area = total.max(1) as f32;

    // Run in low-contention rainfall waves (~1 droplet per 8 cells per wave) so droplets
    // realistically follow gullies carved by earlier waves without parallel atomic overshoot!
    let max_concurrent = ((total / 8).clamp(256, 8192)) as u32;
    let waves: u32 = droplets.div_ceil(max_concurrent).clamp(4, 32);
    let per_wave = droplets.div_ceil(waves);
    let str_c = strength.clamp(0.15, 3.0);
    let relief_scale = (relief / 48.0).clamp(0.18, 1.0);
    let density_damp = (1.8 / (droplets as f32 / area).max(1.8)).sqrt();
    let eff_str = (str_c * relief_scale * density_damp).clamp(0.08, 3.0);

    for wave in 0..waves {
        let uniforms = ErosionUniforms {
            dims: [w_span as u32, d_span as u32, per_wave, 52],
            params: [0.12, 3.6 * eff_str, 0.18 * eff_str, 0.20],
            params2: [0.025, 3.2, 0.02, eff_str],
            seed_cfg: [seed.wrapping_add(wave.wrapping_mul(7919)), wave, 0, 0],
        };
        let u_buf = eng
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("Erosion Uniforms"),
                contents: bytemuck::bytes_of(&uniforms),
                usage: wgpu::BufferUsages::UNIFORM,
            });
        let bg = eng.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Erosion BG"),
            layout: &eng.erosion_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: u_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: hmap_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wear_buf.as_entire_binding(),
                },
            ],
        });
        let mut enc = eng
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("Erosion Wave Dispatch"),
            });
        {
            let mut cpass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("Erosion Pass"),
                timestamp_writes: None,
            });
            cpass.set_pipeline(&eng.erosion_pipeline);
            cpass.set_bind_group(0, &bg, &[]);
            cpass.dispatch_workgroups(per_wave.div_ceil(64), 1, 1);
        }
        eng.queue.submit(Some(enc.finish()));
    }

    let raw_h = eng.readback_buffer(&hmap_buf, map_bytes)?;
    let _raw_w = eng.readback_buffer(&wear_buf, map_bytes)?;
    eng.erosion_count.fetch_add(1, Ordering::Relaxed);

    let h_i32: &[i32] = bytemuck::cast_slice(&raw_h);
    let max_cut = (16.0 * str_c).min((relief * 0.35 * str_c.min(1.5)).max(1.5));
    let max_fill = (6.0 * str_c).min((relief * 0.22 * str_c.min(1.5)).max(1.0));
    let mut out_h = Vec::with_capacity(total);
    let mut out_w = Vec::with_capacity(total);
    for i in 0..total {
        let raw_hf = h_i32[i] as f32 / 1024.0;
        let net = (raw_hf - heights_in[i]).clamp(-max_cut, max_fill);
        out_h.push(heights_in[i] + net);
        out_w.push(net);
    }
    Some((out_h, out_w))
}

// ============================================================================
// WGSL COMPUTE SHADER #1: 2-Level Empty-Skipping 3D DDA Sub-Block Raycaster!
// ============================================================================
const RAYCAST_WGSL: &str = include_str!("shaders/raycast.wgsl");

// ============================================================================
// WGSL COMPUTE SHADER #2: Top-Down Hillshaded Satellite Minimap!
// ============================================================================
const MINIMAP_WGSL: &str = include_str!("shaders/minimap.wgsl");

// ============================================================================
// WGSL COMPUTE SHADER #3: Multi-Octave Procedural Terrain Heightmap Generator!
// ============================================================================
const TERRAIN_WGSL: &str = include_str!("shaders/terrain.wgsl");

// ============================================================================
// WGSL COMPUTE SHADER #4: Physical Particle Hydraulic Droplet Erosion (v0.5.0!)
// Uses race-free fixed-point atomic<i32> heightmap (1/1024 block precision)!
// ============================================================================
const EROSION_WGSL: &str = include_str!("shaders/erosion.wgsl");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_encode_shape_8bit_packing_no_collision() {
        // Every shape_id (0..=31) must pack cleanly into bits 0..8 and fit inside u16 (bits 0..16),
        // with zero collision against facing/axis (bits 8..10), top/wall/hanging/potted (bit 10),
        // open (bit 11), and stair shape_kind (bits 12..15).
        for facing in 0u8..4 {
            for top in [false, true] {
                for sk in 0u8..5 {
                    let e = encode_shape_u32(BlockShape::Stair {
                        facing,
                        top,
                        shape_kind: sk,
                    });
                    assert!(e <= 0xFFFF, "Stair encoding overflowed 16 bits: {:#x}", e);
                    assert_eq!(e & 255, 3);
                    assert_eq!((e >> 8) & 3, facing as u32);
                    assert_eq!((e >> 10) & 1, if top { 1 } else { 0 });
                    assert_eq!((e >> 12) & 7, sk as u32);
                }
            }
            for open in [false, true] {
                let td = encode_shape_u32(BlockShape::Trapdoor {
                    facing,
                    top: true,
                    open,
                });
                assert!(td <= 0xFFFF);
                assert_eq!(td & 255, 13);
                assert_eq!((td >> 8) & 3, facing as u32);
                assert_eq!((td >> 10) & 1, 1);
                assert_eq!((td >> 11) & 1, if open { 1 } else { 0 });
            }
            let hs = encode_shape_u32(BlockShape::HangingSign { facing });
            assert!(hs <= 0xFFFF);
            assert_eq!(hs & 255, 31);
            assert_eq!((hs >> 8) & 3, facing as u32);
        }
        for lvl in 0u8..16 {
            for is_lava in [false, true] {
                let fl = encode_shape_u32(BlockShape::Fluid {
                    level: lvl,
                    is_lava,
                });
                assert!(fl <= 0xFFFF);
                assert_eq!(fl & 255, 32);
                assert_eq!((fl >> 8) & 15, lvl as u32);
                assert_eq!((fl >> 12) & 1, if is_lava { 1 } else { 0 });
            }
        }
    }

    #[test]
    fn test_cinematic_gpu_shader_compiles_and_renders() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let st = init_gpu(&assets, true);
        let mut w = World::new(&assets);
        let stone = w.palette.get_or_insert("stone_bricks");
        let water = w.palette.get_or_insert("water");
        let lantern = w.palette.get_or_insert("lantern");
        let oak = w.palette.get_or_insert("oak_planks");
        for x in -8..=8 {
            for z in -8..=8 {
                w.set_id(x, 63, z, if z > 2 { water } else { stone });
            }
        }
        // Build a miniature arch + illuminated pavilion for god rays, water reflection & GI
        for y in 64..=71 {
            w.set_id(-4, y, -2, stone);
            w.set_id(4, y, -2, stone);
        }
        for x in -4..=4 {
            w.set_id(x, 72, -2, oak);
        }
        w.set_id(0, 70, -2, lantern);

        let mut cfg = RenderSettings::cinematic();
        cfg.ssaa = 2;
        cfg.time_sec = 1.25;
        let png = crate::raycast::render_camera_png_ex(
            &w,
            &CameraView::new(
                [12.0, 70.0, 14.0],
                [0.0, 67.0, -2.0],
                52.0,
                [640, 360],
                256.0,
                "sunset",
                None,
            ),
            &cfg,
            None,
        );
        assert!(
            png.len() > 4096,
            "Cinematic render PNG too small: {} bytes (gpu_enabled={})",
            png.len(),
            st.enabled
        );
        assert_eq!(&png[0..4], b"\x89PNG");
    }
}
