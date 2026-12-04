use crate::palette::BlockShape;
use crate::world::World;
use bytemuck::{Pod, Zeroable};
use image::{ImageBuffer, Rgba};
use rayon::prelude::*;
use serde::Serialize;
use std::io::Cursor;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use wgpu::util::DeviceExt;

#[derive(Debug, Clone, Serialize)]
pub struct GpuStatus {
    pub enabled: bool,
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
    /// bit 0 = transparent, bit 1 = emissive, bit 2 = is_water, bit 3 = is_full_cube, bits 4..7 = camera_tint_code (0..5), bit 7 = custom casts_shadow
    flags: u32,
    /// packed 0x00RRGGBB for fast minimap shading
    rgb: u32,
    /// Start index into `custom_boxes` storage buffer for baked 3D mod models
    custom_offset: u32,
    /// Number of boxes in `custom_boxes` (0 = use built-in vanilla `shape_id`)
    custom_count: u32,
    _pad0: u32,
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

/// Render quality & studio parameters for Ouranos GPU Raytracer (Standard vs Pro Cinematic Studio).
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
    cam: [f32; 4],       // xyz + fov_half_h
    fwd: [f32; 4],       // xyz + fov_half_w
    right: [f32; 4],     // xyz + max_dist
    up: [f32; 4],        // xyz + fog_start
    sun: [f32; 4],       // xyz + ambient_scale
    grid_min: [i32; 4],  // min_cx, min_sy, min_cz, time_mode (0=day,1=sunset,2=twilight,3=night,4=continuous)
    grid_dim: [u32; 4],  // nx, ny, nz, atlas_grid_cols
    img_cfg: [u32; 4],   // width, height, tile_px, atlas_px
    bmin: [f32; 4],      // world AABB min xyz + num_lights (f32)
    bmax: [f32; 4],      // world AABB max xyz + clip_y (f32)
    studio0: [f32; 4],   // [cinematic (0/1), ssaa (1/2), time_sec, fog_density]
    studio1: [f32; 4],   // [gi_strength, exposure, sun_softness, water_reflect (0/1)]
    studio2: [f32; 4],   // [dof_focus_dist, dof_aperture, bloom_strength, rgbe_hdr_out (0/1)]
    studio3: [f32; 4],   // [weather_mode (0=clear,1=rain,2=snow,3=fireflies), weather_intensity, 0.0, 0.0]
    tile_cfg: [u32; 4],  // [y_offset, tile_h, full_w, full_h]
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
    origin: [i32; 4],    // x0, z0, cx, cz
    radii: [i32; 4],     // rx, rz, w_span, d_span
    heights: [i32; 4],   // base_y, water_y, peak_h, profile_id
    limits: [i32; 4],    // min_y_clamp, max_y_clamp, plaza_y, seed
    plaza: [f32; 4],     // plaza_r, 0, 0, 0
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct ErosionUniforms {
    dims: [u32; 4],    // w, d, num_droplets, max_lifetime
    params: [f32; 4],  // inertia, capacity_mult, erode_speed, deposit_speed
    params2: [f32; 4], // evap_speed, gravity, min_slope, strength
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
    atlas: std::sync::RwLock<GpuAtlasState>,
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
        BlockShape::Stair { facing, top, shape_kind } => {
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
            13 | (((facing as u32) & 3) << 8) | (if top { 1 << 10 } else { 0 }) | (if open { 1 << 11 } else { 0 })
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
/// Explicitly rejects software/virtual adapters so CPU-only machines stay fast on Rayon!
pub fn init_gpu(assets_dir: &Path, enable_gpu: bool) -> GpuStatus {
    let eng_opt = GPU_SINGLETON.get_or_init(|| {
        if !enable_gpu || std::env::var("OURANOS_NO_GPU").map(|v| v == "1" || v.eq_ignore_ascii_case("true")).unwrap_or(false) {
            return None;
        }
        try_create_gpu_engine(assets_dir)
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
    let Ok(g) = eng.atlas.read() else {
        return;
    };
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
                eng.queue.write_buffer(&g.buf, byte_off, &rgba[src_off..src_off + row_bytes]);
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
                .ok()
                .and_then(|g| g.as_ref().map(|c| c.vram_bytes as f64 / (1024.0 * 1024.0)))
                .unwrap_or(0.0);
            GpuStatus {
                enabled: true,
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
    candidates.sort_by(|a, b| b.0.cmp(&a.0));

    let (_, adapter) = candidates.into_iter().next()?;
    let info = adapter.get_info();
    let ad_limits = adapter.limits();

    // Request generous storage buffer size (up to 512 MiB clamped to adapter hardware limit)
    let mut req_limits = wgpu::Limits::downlevel_defaults();
    let cap_storage = ad_limits.max_storage_buffer_binding_size.min(512 * 1024 * 1024);
    let cap_buffer = ad_limits.max_buffer_size.min(512 * 1024 * 1024);
    req_limits.max_storage_buffer_binding_size = cap_storage;
    req_limits.max_buffer_size = cap_buffer;
    req_limits.max_storage_buffers_per_shader_stage = ad_limits.max_storage_buffers_per_shader_stage.min(8);
    req_limits.max_compute_workgroup_size_x = ad_limits.max_compute_workgroup_size_x.min(256);
    req_limits.max_compute_workgroup_size_y = ad_limits.max_compute_workgroup_size_y.min(256);
    req_limits.max_compute_invocations_per_workgroup = ad_limits.max_compute_invocations_per_workgroup.min(256);

    let (device, queue) = pollster::block_on(adapter.request_device(
        &wgpu::DeviceDescriptor {
            label: Some("Ouranos Hardware GPU Compute Device"),
            required_features: wgpu::Features::empty(),
            required_limits: req_limits,
            memory_hints: wgpu::MemoryHints::Performance,
        },
        None,
    ))
    .ok()?;

    // Load MC 1.21.11 Atlas PNG & meta ONCE into VRAM!
    let meta_str = std::fs::read_to_string(assets_dir.join("atlas_meta.json")).ok()?;
    let meta_v: serde_json::Value = serde_json::from_str(&meta_str).ok()?;
    let atlas_grid_cols = meta_v.get("grid_cols").and_then(|v| v.as_u64()).unwrap_or(16) as u32;
    let atlas_tile_px = meta_v.get("tile_px").and_then(|v| v.as_u64()).unwrap_or(16) as u32;
    let atlas_px = meta_v.get("atlas_px").and_then(|v| v.as_u64()).unwrap_or(256) as u32;
    let img = image::open(assets_dir.join("atlas.png")).ok()?.to_rgba8();
    let atlas_raw = img.into_raw();
    let atlas_u32: Vec<u32> = atlas_raw
        .chunks_exact(4)
        .map(|c| (c[0] as u32) | ((c[1] as u32) << 8) | ((c[2] as u32) << 16) | ((c[3] as u32) << 24))
        .collect();
    let atlas_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("Ouranos Atlas RGBA Buffer"),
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
            bgl_entry(1, wgpu::BufferBindingType::Storage { read_only: true }),  // page_table
            bgl_entry(2, wgpu::BufferBindingType::Storage { read_only: true }),  // section_blocks
            bgl_entry(3, wgpu::BufferBindingType::Storage { read_only: true }),  // palette
            bgl_entry(4, wgpu::BufferBindingType::Storage { read_only: true }),  // atlas
            bgl_entry(5, wgpu::BufferBindingType::Storage { read_only: false }), // output_rgba
            bgl_entry(6, wgpu::BufferBindingType::Storage { read_only: true }),  // custom_boxes (baked 3D mod models)
        ],
    });
    let raycast_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("Ouranos Raycast WGSL"),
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
            bgl_entry(1, wgpu::BufferBindingType::Storage { read_only: true }),  // page_table
            bgl_entry(2, wgpu::BufferBindingType::Storage { read_only: true }),  // section_blocks
            bgl_entry(3, wgpu::BufferBindingType::Storage { read_only: true }),  // palette
            bgl_entry(4, wgpu::BufferBindingType::Storage { read_only: false }), // output_rgba
        ],
    });
    let minimap_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("Ouranos Minimap WGSL"),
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
        label: Some("Ouranos Terrain WGSL"),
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
        label: Some("Ouranos Hydraulic Erosion WGSL"),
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
        atlas: std::sync::RwLock::new(GpuAtlasState {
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
            .chunks_exact(4)
            .map(|c| (c[0] as u32) | ((c[1] as u32) << 8) | ((c[2] as u32) << 16) | ((c[3] as u32) << 24))
            .collect();
        if atlas_u32.is_empty() {
            return;
        }
        let new_buf = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Ouranos Dynamic Mod+Vanilla Atlas RGBA Buffer"),
            contents: bytemuck::cast_slice(&atlas_u32),
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        });
        if let Ok(mut g) = self.atlas.write() {
            g.buf = new_buf;
            g.grid_cols = grid_cols;
            g.tile_px = tile_px;
            g.atlas_px = atlas_px;
        }
        if let Ok(mut wc) = self.world_cache.lock() {
            *wc = None; // Force re-upload of refreshed palette tile indices on next capture
        }
    }

    /// Ensure this World's exact revision is resident in VRAM (0 bytes uploaded on cache hit!).
    fn ensure_world_uploaded(&self, world: &World) -> Option<std::sync::MutexGuard<'_, Option<CachedWorldVram>>> {
        let wkey = world.uid;
        let chunk_count = world.chunks.len();
        let non_air_total: usize = world.chunks.values().map(|c| c.non_air).sum();
        let mut guard = self.world_cache.lock().ok()?;
        if let Some(ref c) = *guard {
            if c.world_key == wkey
                && c.revision == world.revision
                && c.chunk_count == chunk_count
                && c.non_air_total == non_air_total
            {
                return Some(guard);
            }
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
        let page_len = (nx as usize).checked_mul(ny as usize)?.checked_mul(nz as usize)?;
        let blocks_bytes = (num_sections as u64) * 8192;
        let page_bytes = (page_len as u64) * 4;
        if blocks_bytes > self.max_storage_bytes || page_bytes > self.max_storage_bytes {
            return None; // Exceeds single GPU storage binding -> transparent CPU fallback!
        }

        let mut page_table = vec![0xFFFF_FFFFu32; page_len];
        let mut section_blocks: Vec<u32> = Vec::with_capacity(num_sections * 2048);
        let mut pool_idx = 0u32;

        for (&(cx, cz), col) in &world.chunks {
            if col.non_air == 0 {
                continue;
            }
            let gx = (cx - min_cx) as usize;
            let gz = (cz - min_cz) as usize;
            for (&sy, sec) in &col.sections {
                if sec.non_air == 0 {
                    continue;
                }
                let gy = (sy - min_sy) as usize;
                let pidx = (gy * (nz as usize) + gz) * (nx as usize) + gx;
                page_table[pidx] = pool_idx;
                pool_idx += 1;
                // Pack 2 x u16 block IDs per u32 (4096 blocks = 2048 u32 = 8 KB/section!)
                for pair in sec.blocks.chunks_exact(2) {
                    section_blocks.push((pair[0] as u32) | ((pair[1] as u32) << 16));
                }
            }
        }

        let mut custom_boxes_gpu: Vec<GpuModelBox> = Vec::new();
        let palette_gpu: Vec<GpuBlockVis> = world
            .palette
            .id_to_vis
            .iter()
            .map(|v| {
                let tint_c = crate::palette::camera_tint_code(&v.base_name) as u32;
                let mut custom_offset = 0u32;
                let mut custom_count = 0u32;
                let mut casts_shadow_bit = 0u32;
                if let Some(ref baked) = v.baked_model {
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
                            bmin_rot: [b.bmin[0], b.bmin[1], b.bmin[2], if b.has_rot { 1.0 } else { 0.0 }],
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
                    | casts_shadow_bit;
                let rgb = ((v.rgb[0] as u32) << 16) | ((v.rgb[1] as u32) << 8) | (v.rgb[2] as u32);
                GpuBlockVis {
                    tiles_ts: (v.top_tile as u32) | ((v.side_tile as u32) << 16),
                    tile_b_shape: (v.bottom_tile as u32) | (encode_shape_u32(v.shape) << 16),
                    flags,
                    rgb,
                    custom_offset,
                    custom_count,
                    _pad0: 0,
                    _pad1: 0,
                }
            })
            .collect();

        if custom_boxes_gpu.is_empty() {
            custom_boxes_gpu.push(GpuModelBox::zeroed());
        }
        let boxes_bytes = (custom_boxes_gpu.len() * std::mem::size_of::<GpuModelBox>()) as u64;
        if boxes_bytes > self.max_storage_bytes {
            return None;
        }

        let page_table_buf = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("World Page Table"),
            contents: bytemuck::cast_slice(&page_table),
            usage: wgpu::BufferUsages::STORAGE,
        });
        let section_blocks_buf = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("World Section Blocks"),
            contents: bytemuck::cast_slice(&section_blocks),
            usage: wgpu::BufferUsages::STORAGE,
        });
        let palette_buf = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("World Palette LUT"),
            contents: bytemuck::cast_slice(&palette_gpu),
            usage: wgpu::BufferUsages::STORAGE,
        });
        let custom_boxes_buf = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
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
        let mut enc = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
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

/// GPU-Accelerated 3D DDA Camera Raycaster (Standard Preview — returns `Some(png_bytes)` on GPU, or `None` for CPU fallback).
#[allow(dead_code)]
pub fn gpu_render_camera_png(
    world: &World,
    cam: [f32; 3],
    look_at: [f32; 3],
    fov_deg: f32,
    width: u32,
    height: u32,
    max_dist: f32,
    time_of_day: &str,
    clip_y: Option<i32>,
) -> Option<Vec<u8>> {
    gpu_render_camera_png_ex(
        world,
        cam,
        look_at,
        fov_deg,
        width,
        height,
        max_dist,
        time_of_day,
        clip_y,
        &RenderSettings::standard(),
        None,
    )
}

/// Extended GPU Raycaster returning PNG bytes (supports up to 4K `3840x2160` + Pro Cinematic Studio effects!).
#[allow(dead_code)]
pub fn gpu_render_camera_png_ex(
    world: &World,
    cam: [f32; 3],
    look_at: [f32; 3],
    fov_deg: f32,
    width: u32,
    height: u32,
    max_dist: f32,
    time_of_day: &str,
    clip_y: Option<i32>,
    settings: &RenderSettings,
    on_progress: Option<&mut dyn FnMut(f32)>,
) -> Option<Vec<u8>> {
    let w = width.clamp(160, 3840);
    let h = height.clamp(120, 2160);
    let rgba_raw = gpu_render_camera_rgba_ex(
        world,
        cam,
        look_at,
        fov_deg,
        w,
        h,
        max_dist,
        time_of_day,
        clip_y,
        settings,
        on_progress,
    )?;
    let img: ImageBuffer<Rgba<u8>, Vec<u8>> = ImageBuffer::from_raw(w, h, rgba_raw)?;
    let mut out = Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).ok()?;
    Some(out.into_inner())
}

/// Extended GPU Raycaster returning raw tightly-packed RGBA8 bytes (zero PNG overhead for 60fps MP4 video piping!).
/// Automatically tiles heavy 4K / Cinematic frames into scanline bands to stay 100% immune to GPU TDR watchdogs.
pub fn gpu_render_camera_rgba_ex(
    world: &World,
    cam: [f32; 3],
    look_at: [f32; 3],
    fov_deg: f32,
    width: u32,
    height: u32,
    max_dist: f32,
    time_of_day: &str,
    clip_y: Option<i32>,
    settings: &RenderSettings,
    mut on_progress: Option<&mut dyn FnMut(f32)>,
) -> Option<Vec<u8>> {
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

    let up_ref = if fwd[1].abs() > 0.98 { [0.0, 0.0, -1.0] } else { [0.0, 1.0, 0.0] };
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

    let sun_raw = settings.sun_dir_override.unwrap_or_else(|| match time_mode {
        1 => [0.78f32, 0.28, 0.56],
        2 | 3 => [-0.45f32, 0.58, -0.68],
        _ => [0.54f32, 0.72, 0.43],
    });
    let sl = (sun_raw[0] * sun_raw[0] + sun_raw[1] * sun_raw[1] + sun_raw[2] * sun_raw[2]).sqrt().max(1e-5);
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

    let collected_lights = crate::raycast::collect_emissive_lights(world, look_at, clip_y, MAX_GPU_LIGHTS);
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
    let ssaa_eff = if eff_cinematic || settings.vanilla { settings.ssaa.clamp(1, 2) } else { 1 };
    let dof_ap = if eff_cinematic { settings.dof_aperture.clamp(0.0, 1.2) } else { 0.0 };
    let dof_focus = if settings.dof_focus_dist > 0.2 {
        settings.dof_focus_dist.clamp(1.0, 4000.0)
    } else {
        fl.clamp(1.0, 4000.0)
    };
    let bloom_str = if eff_cinematic { settings.bloom_strength.clamp(0.0, 2.0) } else { 0.0 };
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
    let weather_int = if weather_mode_f > 0.5 { settings.weather_intensity.clamp(0.1, 1.8) } else { 0.0 };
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

    let atlas_guard = eng.atlas.read().ok()?;
    let out_bytes = (w as u64) * (h as u64) * 4;
    if out_bytes > eng.max_storage_bytes {
        return None;
    }
    let out_buf = eng.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Raycast Output"),
        size: out_bytes,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });

    // Tile heavy Cinematic / 4K / Bokeh DOF frames into horizontal bands so no single GPU submission risks Windows TDR timeout!
    let pixels = (w as u64) * (h as u64);
    let spp_est: u64 = if !eff_cinematic {
        if ssaa_eff >= 2 { 4 } else { 1 }
    } else if dof_ap > 0.001 {
        if ssaa_eff >= 2 { 16 } else { 4 }
    } else if ssaa_eff >= 2 {
        4
    } else {
        1
    };
    let band_h: u32 = if eff_cinematic && (pixels * spp_est > 1_200_000) {
        if spp_est >= 16 && w >= 2560 {
            64
        } else if spp_est >= 16 {
            120
        } else if spp_est >= 4 && w >= 2560 {
            180
        } else {
            270
        }
    } else {
        h
    };

    let mut y0 = 0u32;
    while y0 < h {
        let th = band_h.min(h - y0);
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
            tile_cfg: [y0, th, w, h],
            lights_pos,
            lights_col,
        };
        let uniform_buf = eng.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Raycast Uniforms"),
            contents: bytemuck::bytes_of(&uniforms),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let bg = eng.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Raycast BG"),
            layout: &eng.raycast_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: uniform_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: cache.page_table_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 2, resource: cache.section_blocks_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 3, resource: cache.palette_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 4, resource: atlas_guard.buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 5, resource: out_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 6, resource: cache.custom_boxes_buf.as_entire_binding() },
            ],
        });
        let mut enc = eng.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("Raycast Band Dispatch"),
        });
        {
            let mut cpass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("Raycast Pass"),
                timestamp_writes: None,
            });
            cpass.set_pipeline(&eng.raycast_pipeline);
            cpass.set_bind_group(0, &bg, &[]);
            cpass.dispatch_workgroups((w + 7) / 8, (th + 7) / 8, 1);
        }
        eng.queue.submit(Some(enc.finish()));
        if band_h < h {
            eng.device.poll(wgpu::Maintain::Wait);
        }
        y0 += th;
        if let Some(ref mut cb) = on_progress {
            cb((y0 as f32 / h as f32).clamp(0.0, 1.0));
        }
    }
    drop(atlas_guard);
    drop(guard);

    let rgba_raw = eng.readback_buffer(&out_buf, out_bytes)?;
    eng.raycast_count.fetch_add(1, Ordering::Relaxed);
    if use_hdr_bloom {
        Some(apply_hdr_rgbe_bloom_and_aces(&rgba_raw, w as usize, h as usize, bloom_str))
    } else {
        Some(rgba_raw)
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
        for x in 0..w {
            let i = base + x * 4;
            let e = rgbe[i + 3];
            if e == 0 {
                row[x] = [0.0, 0.0, 0.0];
            } else {
                let scale = f32::from_bits(((e as i32 - 128 + 127).clamp(1, 254) as u32) << 23) * (1.0 / 256.0);
                row[x] = [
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
        for qx in 0..qw {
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
                        let soft = ((br - thresh + knee).clamp(0.0, 2.0 * knee)).powi(2) / (4.0 * knee + 1e-5);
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
            row[qx] = [acc[0] * inv, acc[1] * inv, acc[2] * inv];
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

fn separable_box_blur_rgb(buf: &mut Vec<[f32; 3]>, w: usize, h: usize, radius: usize, passes: usize) {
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
    let (min_x, max_x, min_z, max_z) = match info.bounds {
        Some(b) => {
            let span = (b.max_x - b.min_x + 1).max(b.max_z - b.min_z + 1).max(64);
            let cx = (b.min_x + b.max_x) / 2;
            let cz = (b.min_z + b.max_z) / 2;
            (cx - span / 2, cx + span / 2, cz - span / 2, cz + span / 2)
        }
        None => return None,
    };

    let guard = eng.ensure_world_uploaded(world)?;
    let cache = guard.as_ref()?;

    let uniforms = MinimapUniforms {
        grid_min: [cache.min_cx, cache.min_sy, cache.min_cz, world.max_y_limit],
        grid_dim: [cache.nx, cache.ny, cache.nz, sz],
        bounds_xz: [min_x, max_x, min_z, max_z],
    };
    let u_buf = eng.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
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
            wgpu::BindGroupEntry { binding: 0, resource: u_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: cache.page_table_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 2, resource: cache.section_blocks_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 3, resource: cache.palette_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 4, resource: out_buf.as_entire_binding() },
        ],
    });

    let mut enc = eng.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("Minimap Dispatch"),
    });
    {
        let mut cpass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("Minimap Pass"),
            timestamp_writes: None,
        });
        cpass.set_pipeline(&eng.minimap_pipeline);
        cpass.set_bind_group(0, &bg, &[]);
        cpass.dispatch_workgroups((sz + 15) / 16, (sz + 15) / 16, 1);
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

/// GPU-Accelerated Multi-Octave Procedural Terrain Heightmap Evaluation (up to 4096x4096 in ~1-3 ms!).
pub fn gpu_compute_terrain_heightmap(
    profile: &str,
    x0: i32,
    z0: i32,
    cx: i32,
    cz: i32,
    rx: i32,
    rz: i32,
    w_span: usize,
    d_span: usize,
    base_y: i32,
    water_y: i32,
    peak_h: i32,
    plaza_r: f32,
    plaza_y: i32,
    min_y_clamp: i32,
    max_y_clamp: i32,
    seed: u32,
) -> Option<Vec<i32>> {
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

    let u_buf = eng.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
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
            wgpu::BindGroupEntry { binding: 0, resource: u_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: out_buf.as_entire_binding() },
        ],
    });

    let mut enc = eng.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("Terrain Dispatch"),
    });
    {
        let mut cpass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("Terrain Pass"),
            timestamp_writes: None,
        });
        cpass.set_pipeline(&eng.terrain_pipeline);
        cpass.set_bind_group(0, &bg, &[]);
        cpass.dispatch_workgroups((w_span as u32 + 15) / 16, (d_span as u32 + 15) / 16, 1);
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
        .map(|&h| (h * 1024.0).round().clamp(-1_000_000_000.0, 1_000_000_000.0) as i32)
        .collect();
    let wear_zero = vec![0i32; total];

    let hmap_buf = eng.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("Erosion Atomic Heightmap"),
        contents: bytemuck::cast_slice(&fp_in),
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
    });
    let wear_buf = eng.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("Erosion Atomic Wear Map"),
        contents: bytemuck::cast_slice(&wear_zero),
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
    });

    // Run in low-contention rainfall waves (~1 droplet per 8 cells per wave) so droplets
    // realistically follow gullies carved by earlier waves without parallel atomic overshoot!
    let max_concurrent = ((total / 8).clamp(256, 8192)) as u32;
    let waves: u32 = ((droplets + max_concurrent - 1) / max_concurrent).clamp(4, 32);
    let per_wave = (droplets + waves - 1) / waves;
    let str_c = strength.clamp(0.15, 3.0);

    for wave in 0..waves {
        let uniforms = ErosionUniforms {
            dims: [w_span as u32, d_span as u32, per_wave, 52],
            params: [0.12, 3.6 * str_c, 0.18 * str_c, 0.20],
            params2: [0.025, 3.2, 0.02, str_c],
            seed_cfg: [seed.wrapping_add(wave.wrapping_mul(7919)), wave, 0, 0],
        };
        let u_buf = eng.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Erosion Uniforms"),
            contents: bytemuck::bytes_of(&uniforms),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let bg = eng.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Erosion BG"),
            layout: &eng.erosion_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: u_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: hmap_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 2, resource: wear_buf.as_entire_binding() },
            ],
        });
        let mut enc = eng.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("Erosion Wave Dispatch"),
        });
        {
            let mut cpass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("Erosion Pass"),
                timestamp_writes: None,
            });
            cpass.set_pipeline(&eng.erosion_pipeline);
            cpass.set_bind_group(0, &bg, &[]);
            cpass.dispatch_workgroups((per_wave + 63) / 64, 1, 1);
        }
        eng.queue.submit(Some(enc.finish()));
    }

    let raw_h = eng.readback_buffer(&hmap_buf, map_bytes)?;
    let _raw_w = eng.readback_buffer(&wear_buf, map_bytes)?;
    eng.erosion_count.fetch_add(1, Ordering::Relaxed);

    let h_i32: &[i32] = bytemuck::cast_slice(&raw_h);
    let max_cut = 16.0 * str_c;
    let max_fill = 6.0 * str_c;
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
const RAYCAST_WGSL: &str = r#"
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
    let sb = palette[bid].tile_b_shape >> 16u;
    if ((sb & 255u) != 32u) { return false; }
    let nb_lava = ((sb >> 12u) & 1u) != 0u;
    return nb_lava == is_lava;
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
                    let lvl = (palette[nid].tile_b_shape >> 24u) & 15u;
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

fn cm_local_st(fidx: u32, hp: vec3<f32>, b0: vec3<f32>, b1: vec3<f32>) -> vec2<f32> {
    let d = max(b1 - b0, vec3<f32>(1e-4));
    var s = 0.0;
    var t = 0.0;
    if (fidx == 0u) {
        s = (hp.x - b0.x) / d.x; t = (hp.z - b0.z) / d.z;
    } else if (fidx == 1u) {
        s = (hp.x - b0.x) / d.x; t = (b1.z - hp.z) / d.z;
    } else if (fidx == 2u) {
        s = (b1.z - hp.z) / d.z; t = (b1.y - hp.y) / d.y;
    } else if (fidx == 3u) {
        s = (hp.z - b0.z) / d.z; t = (b1.y - hp.y) / d.y;
    } else if (fidx == 4u) {
        s = (hp.x - b0.x) / d.x; t = (b1.y - hp.y) / d.y;
    } else {
        s = (b1.x - hp.x) / d.x; t = (b1.y - hp.y) / d.y;
    }
    return clamp(vec2<f32>(s, t), vec2<f32>(0.0), vec2<f32>(1.0));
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

        let thin = (b1 - b0) < vec3<f32>(0.004);
        let p0 = select(b0, b0 - vec3<f32>(0.002), thin);
        let p1 = select(b1, b1 + vec3<f32>(0.002), thin);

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
            let tc = select(t_ex, t_en, side_pass == 0u);
            let min_ok = select(min_ex, min_en, side_pass == 0u);
            if (tc < min_ok || tc >= best.t) { continue; }
            let ax = select(ex_ax, en_ax, side_pass == 0u);
            let sg = select(ex_sg, en_sg, side_pass == 0u);
            let fidx = cm_face_from_axis_sign(ax, sg);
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

            var n_l = cm_face_normal(fidx);
            if (side_pass == 1u) { n_l = -n_l; }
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
        vec3<f32>(1.08, 0.98, 0.84),
        vec3<f32>(1.15, 0.96, 0.72),
        vec3<f32>(0.55, 0.70, 0.90),
        1.75, 0.56, 0.95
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

fn cinematic_sky_lin(rd: vec3<f32>, sun: vec3<f32>, rig: SkyLightRig, mode: i32) -> vec3<f32> {
    let dy = max(rd.y, 0.0);
    let grad = pow(dy, 0.52);
    var col = mix(rig.horizon, rig.zenith, grad);
    // Warm horizon atmospheric scatter band near the sun azimuth
    let sd = max(dot(rd, sun), 0.0);
    let h_band = exp(-abs(rd.y) * 5.2);
    col = col + rig.beam_col * (pow(sd, 6.0) * 0.32 * h_band);
    // Mie sun aureole + crisp solar disc
    col = col + rig.sun_col * (pow(sd, 48.0) * 0.55);
    if (sd > 0.9965) {
        let disc = smoothstep(0.9965, 0.9994, sd);
        col = col + rig.sun_col * (disc * 4.2);
    }
    // Subtle high-altitude procedural clouds (non-intrusive architectural sky backdrop)
    if (rd.y > 0.04) {
        let cu = rd.xz / (rd.y + 0.14) * 1.45 + vec2<f32>(U.studio0.z * 0.015, U.studio0.z * 0.008);
        let cw = sin(cu.x * 1.7 + sin(cu.y * 1.3)) * cos(cu.y * 1.5 - cos(cu.x * 0.9));
        let cw2 = sin(cu.x * 3.8 - cu.y * 2.4) * 0.5;
        let cloud = smoothstep(0.32, 0.88, cw * 0.65 + cw2 * 0.35 + 0.18) * smoothstep(0.04, 0.24, rd.y);
        let cloud_c = mix(rig.horizon * 1.12, rig.sun_col * 1.15, pow(sd, 3.0) * 0.6 + 0.15);
        col = mix(col, cloud_c, cloud * 0.30);
    }
    // Delicate pinpoint starfield in twilight / night skies (smooth circular stars, zero blocky squares!)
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
            col = col + star_tint * (pt * 2.2 * night_w * twinkle);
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
            let is_trans = (v.flags & 1u) != 0u;
            if ((v.flags & 8u) != 0u || (v.flags & 128u) != 0u || sh_id == 1u || sh_id == 2u || sh_id == 3u) {
                return 0.0;
            }
            if (is_trans && !is_water && sh_id == 0u) {
                // Dappled partial shadow through leaves & stained glass!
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

        for (var i = 0u; i < steps; i = i + 1u) {
            let t = t_start + (f32(i) + j) * dt;
            let p = ray_o + rd * t;
            // Smooth ellipsoid fade to 0 at world AABB borders -> ZERO visible fog box on void worlds!
            let rel_n = (p - b_center) / b_half;
            let edge_w = smoothstep(1.0, 0.58, length(rel_n));
            if (edge_w < 0.002) { continue; }
            let h_rel = max(p.y - fog_base_y, 0.0);
            let h_fall = exp(-h_rel * 0.018);
            let sigma = (0.0018 + 0.0044 * h_fall) * fog_den * edge_w;
            let sv = trace_shadow_trans(p, sun, 96.0);
            let beam = rig.beam_col * (sv * phase_boost * rig.sun_strength * 0.55);
            let mist = select(vec3<f32>(0.0), rig.mist_col * (0.24 * rig.sky_ambient), got_hit);
            scatter = scatter + trans * sigma * dt * (beam + mist);
            if (got_hit) {
                trans = trans * exp(-sigma * dt * 0.85);
            }
        }
    }

    // Subtle volumetric lantern / campfire bloom halo for visible emissive lights!
    let n_lights = u32(clamp(U.bmin.w, 0.0, 64.0));
    if (n_lights > 0u) {
        let halo_scale = 0.062 * rig.light_boost;
        for (var li = 0u; li < n_lights; li = li + 1u) {
            let lp = U.lights_pos[li];
            let lc = U.lights_col[li];
            let to_l = lp.xyz - ray_o;
            let proj = dot(to_l, rd);
            if (proj <= 0.5 || proj >= t_end + 0.6) { continue; }
            let perp = to_l - rd * proj;
            let perp2 = dot(perp, perp);
            if (perp2 > 4.8) { continue; }
            let glow = exp(-perp2 * 1.45) / (1.0 + 0.0022 * proj * proj);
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
                                var sun_vis = 0.72;
                                if (dot(nrm, sun) > 0.05) {
                                    sun_vis = trace_shadow(hp + nrm * 0.06, sun, 110.0);
                                }
                                let sh_f = fshade * (0.45 + 0.55 * sun_vis) * U.sun.w * ao;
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
    let px = gid.x;
    let py = U.tile_cfg.x + gid.y;
    if (px >= w || gid.y >= U.tile_cfg.y || py >= h) { return; }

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
            out_pixels[py * w + px] = encode_rgbe(hdr);
            return;
        }
        let mapped = lin_to_srgb(aces_filmic(hdr));
        let r8 = u32(clamp(mapped.x, 0.0, 1.0) * 255.0);
        let g8 = u32(clamp(mapped.y, 0.0, 1.0) * 255.0);
        let b8 = u32(clamp(mapped.z, 0.0, 1.0) * 255.0);
        out_pixels[py * w + px] = r8 | (g8 << 8u) | (b8 << 16u) | (255u << 24u);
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
            out_pixels[py * w + px] = 0u;
        } else {
            let inv_a = 1.0 / clamp(avg.w, 0.0005, 1.0);
            let final_c = clamp(avg.xyz * inv_a, vec3<f32>(0.0), vec3<f32>(1.0));
            let r8 = u32(final_c.x * 255.0);
            let g8 = u32(final_c.y * 255.0);
            let b8 = u32(final_c.z * 255.0);
            let a8 = u32(clamp(avg.w, 0.0, 1.0) * 255.0);
            out_pixels[py * w + px] = r8 | (g8 << 8u) | (b8 << 16u) | (a8 << 24u);
        }
        return;
    }

    let final_c = clamp(avg.xyz, vec3<f32>(0.0), vec3<f32>(1.0));
    let r8 = u32(final_c.x * 255.0);
    let g8 = u32(final_c.y * 255.0);
    let b8 = u32(final_c.z * 255.0);
    out_pixels[py * w + px] = r8 | (g8 << 8u) | (b8 << 16u) | (255u << 24u);
}
"#;

// ============================================================================
// WGSL COMPUTE SHADER #2: Top-Down Hillshaded Satellite Minimap!
// ============================================================================
const MINIMAP_WGSL: &str = r#"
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
"#;

// ============================================================================
// WGSL COMPUTE SHADER #3: Multi-Octave Procedural Terrain Heightmap Generator!
// ============================================================================
const TERRAIN_WGSL: &str = r#"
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
    } else if (prof == 4) { // hill
        let dome = pow(max(1.0 - rad_j, 0.0), 1.25);
        hf = base_y + dome * peak_h * (0.85 + 0.25 * f);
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
"#;

// ============================================================================
// WGSL COMPUTE SHADER #4: Physical Particle Hydraulic Droplet Erosion (v0.5.0!)
// Uses race-free fixed-point atomic<i32> heightmap (1/1024 block precision)!
// ============================================================================
const EROSION_WGSL: &str = r#"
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
"#;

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
                    let e = encode_shape_u32(BlockShape::Stair { facing, top, shape_kind: sk });
                    assert!(e <= 0xFFFF, "Stair encoding overflowed 16 bits: {:#x}", e);
                    assert_eq!(e & 255, 3);
                    assert_eq!((e >> 8) & 3, facing as u32);
                    assert_eq!((e >> 10) & 1, if top { 1 } else { 0 });
                    assert_eq!((e >> 12) & 7, sk as u32);
                }
            }
            for open in [false, true] {
                let td = encode_shape_u32(BlockShape::Trapdoor { facing, top: true, open });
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
                let fl = encode_shape_u32(BlockShape::Fluid { level: lvl, is_lava });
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
            [12.0, 70.0, 14.0],
            [0.0, 67.0, -2.0],
            52.0,
            640,
            360,
            256.0,
            "sunset",
            None,
            &cfg,
            None,
        );
        assert!(png.len() > 4096, "Cinematic render PNG too small: {} bytes (gpu_enabled={})", png.len(), st.enabled);
        assert_eq!(&png[0..4], b"\x89PNG");
    }
}
