# Ouranix Architecture Overview

Ouranix is a single-binary native Rust Minecraft Java Edition (`1.20.1` / `1.21.1` / `1.21.11` / `26.3` + Litematica v7) architectural world engine, multi-profile AI MCP (`progressive` default / `full` 51-tool / `weak` 14-tool) & Pure-TCP server, GPU/CPU offline renderer (`wgpu` compute for raycasting, hydraulic erosion, terrain generation, and minimap; Rayon CPU for greedy chunk meshing, voxel ops, NBT I/O, and audits), and real-time Three.js WebGL2 Ouranix Studio.

## High-Level Topology

```
                  ┌─────────────────────────────────────────────────┐
                  │                 src/main.rs (CLI)               │
                  │  serve (--allow-remote / --trusted-proxy /      │
                  │         --host / --auth-token / --tcp-port)     │
                  └───────────────┬─────────────────┬───────────────┘
                                  │                 │
           HTTP / SSE / WebSocket (:7860)     Pure-TCP NDJSON (:7861)
                                  │                 │
                  ┌───────────────▼───────┐  ┌──────▼──────────────┐
                  │     src/server/       │  │   src/tcp_weak.rs   │
                  │ mod / security / api_ │  │  Token Auth + Panic │
                  │ assets / world / mcp  │  │  Recovery + Receipt │
                  └──────┬────────┬───────┘  └──────┬──────────────┘
                         │        │                 │
            Full (51)    │        │ Weak (14)       │
          ┌──────────────▼──┐   ┌─▼─────────────────▼─┐
          │   src/mcp/      │   │   src/weak_mode.rs  │
          │ manifest.json / │   │  Alive-Silhouette & │
          │ contracts.rs /  │   │  Hard Craft Gates   │
          │ protocol.rs     │   └──────────┬──────────┘
          │ dispatch_io/    │              │
          │ tool_template/  │              │
          │ tool_camera.rs  │              │
          └────────┬────────┘              │
                   └───────────┬───────────┘
                               ▼
    ┌──────────────────────────────────────────────────────────┐
    │                    Core Engine State                     │
    │  WorkflowManager (src/projects.rs) -> World (src/world.rs)│
    │  AssetLibrary (src/library.rs)  | ModRegistry (src/mods.rs)│
    │  src/palette/  | src/variants.rs | src/decisions.rs       │
    │  src/affordance/   | src/micro_details/ | src/audit_log.rs│
    └───────┬──────────────────┬───────────────────┬───────────┘
            │                  │                   │
   ┌────────▼────────┐ ┌───────▼────────┐ ┌────────▼───────────┐
   │ Geometry & Ops  │ │ Audit & Vision │ │ Render & Exporters │
   │ src/ops/        │ │ src/enclosure/ │ │ src/mesher.rs      │
   │ src/ops_geom/   │ │ src/craft_eval/  │ │ src/gpu/           │
   │ src/arch_geom.rs│ │ src/interior.rs│ │ src/raycast.rs   │
   │ src/macro_arch/ │ │ src/vision/    │ │ src/studio_render.rs│
   │ src/botanical.rs│ │ src/morphogen.rs│ │ src/export_mca.rs  │
   │ src/sculpt_tools.rs│ │ src/plan_terrain.rs│ │ src/export_glb.rs│
   │ src/subvoxel.rs │ │ src/color_gradient.rs│ │ src/export_html.rs│
   │                 │ │ src/io_guard.rs│ │ src/export_blueprint_html.rs│
   └─────────────────┘ └────────────────┘ └────────────────────┘
```

### Modular Subdirectories

- `src/palette/`: `mod.rs` (core `Palette` loader, spec normalization & lookup), `shapes.rs` (`BlockShape`, fluid height corners, neighbor connectivity), `vanilla_models.rs` (Mojang baked non-cube 3D models), `geometry.rs` (tinting & sub-voxel box generation), `mod_compat.rs` (live mod connections & copycat baking), `catalog.rs` (item/swatch/search color catalog), `tests.rs`.
- `src/enclosure/`: `mod.rs` (shared helpers & re-exports), `airtight.rs` (`run_enclosure_audit` & `seal_world_enclosure`), `east_asian_roof.rs` (`build_east_asian_roof` & cross-dynasty spline profiles), `chinese_timber.rs` (`build_chinese_column_grid` & `run_chinese_audit`), `attachments.rs` (`BlockAttachmentRule` & gravity/support physics audit), `tests.rs`.
- `src/ops/`: `mod.rs` (noise & JSON helpers), `terrain.rs` (hydraulic erosion, terrain sculpting, sky islands, forest scatter), `blocks.rs` (`fill_box` & `set_blocks` with volume guards), `structure_args.rs` (kind registry, alias normalization & dispatcher), `structures_core.rs` (`plinth`, `hall_box`, `cyl_tower`), `structures_roofs.rs` (`roof_*` primitives), `structures_site.rs` (`arch_bridge`, `colonnade`, `staircase`, `chimney`, `gear_wheel`, `courtyard_wall`, `mega_spire`), `tests.rs`.
- `src/ops_geom/`: `mod.rs` (noise & spline math), `geometry.rs`, `rhai_sculpt.rs` (sandboxed Rhai sculpting + region claim), `replace_and_be.rs` (state-preserving replacement & block entities), `inspect.rs` (`inspect_region`, erosion, survey map).
- `src/macro_arch/`: `mod.rs` (shared palette & slope helpers), `site.rs` (terrain constraints, BFS drainage & hillside grounding), `facade.rs` (CGA facades & arches), `roof.rs` (multi-wing curved roofs), `massing.rs` (macro massing & urban parcels), `audit.rs`.
- `src/craft_eval/`: `mod.rs` (shared voxel/component helpers, weighted heuristic aggregation, pairwise variant comparison), `material.rs` (register classification & non-saturating CIELAB coherence), `geometry.rs` (roof silhouette, eave overhang & rhythm/symmetry), `spatial.rs` (interior walkability & reachability), `intent.rs` (verifiable Intent Ledger), `tests.rs` (CI perturbation suite).
- `src/mcp/`: `contracts.rs` (typed serde parameter validators, fail-loud block/dimension/`@ref` checks & API contract tests), `protocol.rs`, `dispatch_build.rs`, `dispatch_io/` (`mod.rs`, `world_io.rs`, `mods_and_packs.rs`, `display_entities.rs`), `tool_template/` (`mod.rs`, `study.rs`, `library_ops.rs`, `details_ops.rs`), `tool_camera.rs`.

## Concurrency & Locking Discipline

Shared engine state lives in `Arc<AppState>` (`src/server/mod.rs`) using **`parking_lot::{RwLock, Mutex}`** (poison-free by design, so recovering from a handler panic via `catch_unwind` can never trigger a lock-poisoning 500 cascade):

- `workflows: WorkflowManager` (`src/projects.rs`) — holds per-workflow `Arc<parking_lot::RwLock<World>>` + undo/redo stacks + disk persistence.
- `library: Arc<parking_lot::RwLock<AssetLibrary>>` (`src/library.rs`) — persistent Level-3 3D building library & vector index.
- `mods: Arc<parking_lot::RwLock<ModRegistry>>` (`src/mods.rs`) — loaded NeoForge/Fabric/Forge `.jar` block/model definitions and priority `client_jars/` vanilla texture extraction (`src/base_atlas.rs`).

**Strict Lock-Order & Off-Lock Parsing Invariants**:

- Read-only / paste / scatter flows may read `library` before writing `world` (`library.read -> world.write`).
- Debug/test builds enforce the ascending lock hierarchy (`Library (10)` -> `Mods (20)` -> `World (30)`) and forbid disk I/O under `world` lock at runtime via `src/lock_order.rs` (`RankedRwLock`, `assert_no_world_lock_for_io`, plus `parking_lot` deadlock detection).
- Save flows (`ouranix_template(action="save")`) extract a standalone staged `World` snapshot under `mods.read` -> `world.read`, **drop both locks completely**, and only then acquire `library.write` to write files and thumbnails. This prevents ABBA deadlocks and keeps disk I/O off the world lock.
- Heavy binary upload endpoints (`api_voxel_bin`, `api_import_schematic`, `api_inspect_schematic_header`, `api_import_mod`, capped at 256 MiB) decompress and parse OVOX / NBT payloads completely **off-lock inside `tokio::task::spawn_blocking`** before briefly acquiring `world.write()`.

## Security & Reliability Boundaries

- **HTTP Layer (`src/server/security.rs`)**:
  - `security_and_cors_middleware`: rejects non-local `Host` and cross-origin browser `Origin` by default; dynamically reflects allowed origins without `*`; enforces `--auth-token` when configured (header/cookie-only `Bearer` / `X-Ouranix-Token` / `HttpOnly` cookie, `POST /api/auth/session`, and single-use short-TTL `POST /api/auth/exchange` -> `/?code=<nonce>` `303` strip; legacy `?token=` query auth is rejected on all routes).
  - Enforces bounded in-flight concurrency (`Semaphore(64)`) and socket-peer token-bucket rate limiting (honoring rightmost `X-Forwarded-For` only under explicit `--trusted-proxy`).
  - `catch_panic_middleware`: catches unwindable panics per-request and returns JSON `500` without leaking panic payloads or internal paths.
- **Path & I/O Guardrails (`src/io_guard.rs`)**:
  - `resolve_confined_existing_file` confines all static HTTP `/download`, `/vendor`, `/js`, `/library/thumb`, mod, and resource-pack local paths.
  - `resolve_user_path_for_mode` rejects control chars / leading `-` option injection in all modes and strictly confines ALL user file/dir arguments (`ouranix_apply_voxel_bin`, `ouranix_import_world`, `ouranix_build_mapart`, `ouranix_template` import, `ouranix_capture_camera` reference/dir/bgm, and `patch_world_mc_inplace` on MCP & HTTP) inside workspace roots whenever `--allow-remote` is active.
- **Audit Logging (`src/audit_log.rs`)**:
  - Persistent structured JSONL logger (`<root>/audit.jsonl` with 10 MiB rotation) with startup writability check, secret redaction, stderr alerting on write failure, and `audit.write_failures` exposed in `GET /api/info`.
- **Pure-TCP Layer (`src/tcp_weak.rs`)**:
  - Per-connection auth handshake when `--auth-token` is set.
  - Bounded `take(4 MiB + 2)` pre-allocation line reader (prevents unbounded-line OOM), `300s` idle read / `30s` write timeouts, and `tokio::sync::Semaphore(64)` concurrent connection cap.
  - Per-frame `catch_unwind` returning `receipt.v2` error frames (`INTERNAL_PANIC_RECOVERED`).
- **Voxel Operations (`src/ops/`, `src/ops_geom/`)**:
  - Overflow-safe volume caps (`MAX_FILL_BOX_VOLUME`, `MAX_BOUNDS_SCAN_VOLUME`) and explicit error + typo suggestions on unknown `build_structure` kinds.

## Frontend (`web/`)

Zero-build native ES modules running Three.js over WebGL2 (no Node.js / Vite / npm required for releases), embedded by `build.rs` with the default `embed-web` feature and served by `src/server/web_assets.rs`. Explicit `--web-dir` overrides use confined disk files with an embedded fallback; `pnpm dev` uses Vite for live reload and proxies APIs/WebSockets to the Rust backend. Production remains locked down by strict `script-src 'self' 'sha256-...'` CSP (zero `'unsafe-inline'` scripts and zero inline HTML `on*=` attributes):

- `web/index.html`: Studio DOM shell, inline `#ouranixIconSprite` vector icon symbols, collapsible fallback-atlas notice bar, and single-line static Three.js `importmap` (offline `web/vendor/three.module.min.js` & `web/vendor/OrbitControls.js`).
- `web/studio.css`: Ouranix Studio layout, dark theme, viewport overlays, and responsive panels.
- `web/js/ui_bindings.js`: Declarative UI event delegation backed by an explicit `actionRegistry` allowlist (never reads arbitrary `window[name]` globals).
- `web/js/client_jar_modal.js`: Extracted ES module handling the priority `client_jars/` upload/rescan modal and collapsible fallback-atlas warning bar.
- `web/js/studio.js`: Native ES module WebGL2 3D viewport (chunk meshing streamed via WebSocket, Mojang 3D baked block models, 3D audit wireframes, annotation pins, Render Studio controls).
- `web/manual.html` + `web/js/manual.js`: Offline interactive Ore UI manual served at `/manual`.
