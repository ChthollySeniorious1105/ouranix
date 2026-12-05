# Ouranix Architecture Overview

Ouranix is a single-binary native Rust Minecraft Java Edition (`1.20.1` / `1.21.1` / `1.21.11` / `26.3` + Litematica v7) architectural world engine, dual-profile AI MCP / Pure-TCP server, GPU/CPU renderer, and real-time Ouranix Studio WebGL2 studio.

## High-Level Topology

```
                  ┌─────────────────────────────────────────────────┐
                  │                 src/main.rs (CLI)               │
                  │  serve (--allow-remote / --auth-token / --tcp)  │
                  └───────────────┬─────────────────┬───────────────┘
                                  │                 │
           HTTP / SSE / WebSocket (:7860)     Pure-TCP NDJSON (:7861)
                                  │                 │
                  ┌───────────────▼───────┐  ┌──────▼──────────────┐
                  │     src/server.rs     │  │   src/tcp_weak.rs   │
                  │  Security & CORS Guard│  │  Token Auth + Panic │
                  │  Panic Unwind Layer   │  │  Recovery + Receipt │
                  │  Ouranix Studio Static/API  │  └──────┬──────────────┘
                  └──────┬────────┬───────┘         │
                         │        │                 │
            Full (49)    │        │ Weak (13)       │
          ┌──────────────▼──┐   ┌─▼─────────────────▼─┐
          │   src/mcp.rs    │   │   src/weak_mode.rs  │
          │  JSON-RPC 2.0   │   │  Alive-Silhouette & │
          │  Tool Dispatch  │   │  Hard Craft Gates   │
          └────────┬────────┘   └──────────┬──────────┘
                   └───────────┬───────────┘
                               ▼
    ┌──────────────────────────────────────────────────────────┐
    │                    Core Engine State                     │
    │  WorkflowManager (src/projects.rs) -> World (world.rs)   │
    │  AssetLibrary (library.rs)  |  ModRegistry (mods.rs)     │
    │  Palette & Vanilla/Mod Models (palette.rs, mod_models.rs)│
    └───────┬──────────────────┬───────────────────┬───────────┘
            │                  │                   │
   ┌────────▼────────┐ ┌───────▼────────┐ ┌────────▼───────────┐
   │ Geometry & Ops  │ │ Audit & Vision │ │ Render & Exporters │
   │ ops.rs          │ │ enclosure.rs   │ │ mesher.rs / gpu.rs │
   │ ops_geom.rs     │ │ interior.rs    │ │ raycast.rs         │
   │ ops_gothic.rs   │ │ text_vision.rs │ │ studio_render.rs   │
   │ arch_geom.rs    │ │ vision.rs / v2 │ │ export_mca.rs      │
   │ macro_arch.rs   │ │ morphogen.rs   │ │ export_glb.rs      │
   │ botanical.rs    │ │ plan_terrain.rs│ │ export_html.rs     │
   │ sculpt_tools.rs │ │ color_gradient │ │ export_blueprint.. │
   │ subvoxel.rs     │ │ vector_search  │ │ export_datapack.rs │
   └─────────────────┘ └────────────────┘ └────────────────────┘
```

## Concurrency & Locking Discipline

Shared engine state lives in `Arc<AppState>` (`src/server.rs`) using **`parking_lot::{RwLock, Mutex}`** (poison-free by design, so recovering from a handler panic via `catch_unwind` can never trigger a lock-poisoning 500 cascade):
- `workflows: WorkflowManager` — holds per-workflow `Arc<parking_lot::RwLock<World>>` + undo/redo stacks + disk persistence.
- `library: Arc<parking_lot::RwLock<AssetLibrary>>` — persistent Level-3 3D building library & vector index.
- `mods: Arc<parking_lot::RwLock<ModRegistry>>` — loaded NeoForge/Fabric/Forge `.jar` block/model definitions.

**Strict Lock-Order & Off-Lock Parsing Invariants**:
- Read-only / paste / scatter flows may read `library` before writing `world` (`library.read -> world.write`).
- Save flows (`ouranix_template(action="save")`) extract a standalone staged `World` snapshot under `world.read` + `mods.read`, **drop both locks completely**, and only then acquire `library.write` to write files and thumbnails. This prevents ABBA deadlocks and keeps disk I/O off the world lock.
- Heavy binary upload endpoints (`api_voxel_bin`, `api_import_schematic`, `api_inspect_schematic_header`, `api_import_mod`, capped at 256 MiB) decompress and parse OVOX / NBT payloads completely **off-lock inside `tokio::task::spawn_blocking`** before briefly acquiring `world.write()`.

## Security & Reliability Boundaries

- **HTTP Layer (`src/server.rs`)**:
  - `security_and_cors_middleware`: rejects non-local `Host` and cross-origin browser `Origin` by default; dynamically reflects allowed origins without `*`; enforces `--auth-token` when configured (supporting `Bearer`, `X-Ouranix-Token`, `?token=`, and `HttpOnly` cookie on `/`).
  - `catch_panic_middleware`: catches unwindable panics per-request and returns JSON `500` (with zero lock poisoning thanks to `parking_lot`).
- **Pure-TCP Layer (`src/tcp_weak.rs`)**:
  - Per-connection auth handshake when `--auth-token` is set.
  - Bounded `take(4 MiB + 2)` pre-allocation line reader (prevents unbounded-line OOM), `300s` idle read / `30s` write timeouts, and `tokio::sync::Semaphore(64)` concurrent connection cap.
  - Per-frame `catch_unwind` returning `receipt.v2` error frames (`INTERNAL_PANIC_RECOVERED`).
- **Voxel Operations (`src/ops.rs`, `src/ops_geom.rs`)**:
  - Overflow-safe volume caps (`MAX_FILL_BOX_VOLUME`, `MAX_BOUNDS_SCAN_VOLUME`) and explicit error + typo suggestions on unknown `build_structure` kinds.

## Frontend (`web/`)

- `web/index.html`: Self-contained zero-build Ouranix Studio WebGL2 3D viewport (chunk meshing streamed via WebSocket, Mojang 3D baked block models, 3D audit wireframes, annotation pins, Render Studio controls).
- `web/manual.html`: Offline interactive Ore UI manual served directly at `/manual`.
