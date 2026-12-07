// Copyright (c) 2026 Ouranix Contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Zero-dependency performance benchmarks for Ouranix core paths:
//!   cargo bench --bench core_bench
//!
//! Measures:
//!   1. 100k-voxel world construction & exact `World::info()` scan latency
//!   2. CPU greedy chunk meshing throughput (`build_chunk_mesh_v2`)
//!   3. CPU Rayon offline raycast render time (`480x320` standard quality)
//!   4. Litematica v7 & Sponge v3 `.schem` binary export throughput

use ouranix::export_mca::{export_litematic_with_version, export_schem_v3};
use ouranix::gpu::RenderSettings;
use ouranix::mc_version::McVersion;
use ouranix::mesher::mesh_chunks_parallel;
use ouranix::raycast::{CameraView, camera_for_named_view, render_camera_png_with_meta};
use ouranix::world::World;
use std::path::Path;
use std::time::Instant;

fn main() {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let mut world = World::new(&assets);
    let stone = world.palette.get_or_insert("stone_bricks");
    let deepslate = world.palette.get_or_insert("deepslate_tiles");
    let oak = world.palette.get_or_insert("oak_planks");
    let glass = world.palette.get_or_insert("glass_pane");

    // 1. Populate ~100,000 structured voxels (48x48x44 terraced shell + roof)
    let t_build = Instant::now();
    world.begin_tx("bench_100k", true);
    for y in 64..108 {
        for z in -24..24 {
            for x in -24..24 {
                let id = if y == 64 || y == 107 {
                    deepslate
                } else if (x + z) % 7 == 0 && (y % 5 == 2) {
                    glass
                } else if y % 4 == 0 {
                    oak
                } else {
                    stone
                };
                world.set_id(x, y, z, id);
            }
        }
    }
    let dirty = world.commit_tx();
    let build_ms = t_build.elapsed().as_secs_f64() * 1000.0;

    // 2. Exact World::info() (exact bounds + real unique_states + unique_biomes)
    let t_info = Instant::now();
    let info = world.info();
    let info_ms = t_info.elapsed().as_secs_f64() * 1000.0;
    println!(
        "[bench] build_100k: blocks={} chunks={} states={} biomes={} build={:.2}ms info={:.2}ms",
        info.non_air_blocks,
        info.chunk_count,
        info.unique_states,
        info.unique_biomes,
        build_ms,
        info_ms
    );

    // 3. Parallel Rayon greedy chunk meshing throughput across all dirty chunks
    let cols: Vec<(i32, i32)> = dirty.into_iter().collect();
    let t_mesh = Instant::now();
    let bins = mesh_chunks_parallel(&world, &cols);
    let total_mesh_bytes: usize = bins.iter().map(|b| b.len()).sum();
    let mesh_ms = t_mesh.elapsed().as_secs_f64() * 1000.0;
    let chunks_per_sec = (cols.len() as f64) / (mesh_ms / 1000.0).max(1e-6);
    println!(
        "[bench] greedy_mesh: chunks={} bytes={} elapsed={:.2}ms throughput={:.1} chunks/s",
        cols.len(),
        total_mesh_bytes,
        mesh_ms,
        chunks_per_sec
    );

    // 4. CPU Rayon 480x320 render latency
    let b = info.bounds.expect("populated bounds");
    let bounds = [b.min_x, b.min_y, b.min_z, b.max_x, b.max_y, b.max_z];
    let (cam, look_at, fov, max_dist) =
        camera_for_named_view(bounds, "iso_se", "+z", false, 52.0, 480.0 / 320.0);
    let cv = CameraView {
        cam,
        look_at,
        fov_deg: fov,
        width: 480,
        height: 320,
        max_dist,
        time_of_day: "day",
        clip_y: None,
    };
    let t_ray = Instant::now();
    let rendered = render_camera_png_with_meta(&world, &cv, &RenderSettings::standard(), None);
    let ray_ms = t_ray.elapsed().as_secs_f64() * 1000.0;
    println!(
        "[bench] raycast_480x320: renderer={} png_bytes={} elapsed={:.2}ms",
        rendered.renderer,
        rendered.bytes.len(),
        ray_ms
    );

    // 5. Litematica v7 & Sponge v3 export throughput
    let tmp = std::env::temp_dir().join(format!("ouranix_bench_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();

    let t_lit = Instant::now();
    let lit = export_litematic_with_version(
        &world,
        None,
        &tmp,
        Some("bench_lit"),
        Some(McVersion::V1_21_11),
        Some(7),
    )
    .unwrap();
    let lit_ms = t_lit.elapsed().as_secs_f64() * 1000.0;

    let t_sch = Instant::now();
    let sch = export_schem_v3(
        &world,
        None,
        &tmp,
        Some("bench_sch"),
        Some(McVersion::V1_21_11),
    )
    .unwrap();
    let sch_ms = t_sch.elapsed().as_secs_f64() * 1000.0;

    println!(
        "[bench] export: litematic_v7={:.2}ms ({} blocks) | schem_v3={:.2}ms ({} blocks)",
        lit_ms, lit.non_air_blocks, sch_ms, sch.non_air_blocks
    );
    let _ = std::fs::remove_dir_all(&tmp);
}
