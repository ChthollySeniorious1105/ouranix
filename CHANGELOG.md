# Changelog

All notable changes to **Ouranix** are documented in this file.

## [1.2.4] — Security & Reliability Hardening + Universal Hill-Crest Weak Engine

### Security & Access Control
- **Local-Only Default Security Guard (`src/server.rs`)**: Added strict `Host` anti-DNS-rebinding verification, cross-site browser `Origin` anti-CSRF blocking, and dynamic non-wildcard CORS (completely removed `Access-Control-Allow-Origin: *`).
- **Explicit Remote Access Switch (`--allow-remote` & `--auth-token`)**: Added `--allow-remote` (auto-upgrades default `127.0.0.1` bind to `0.0.0.0`) and `--auth-token` / `OURANIX_AUTH_TOKEN` protecting `/mcp`, `/sse`, `/api/*`, `/ws`, and Pure-TCP `:7861` (plus `/?token=` `HttpOnly` cookie convenience for Ouranix Studio UI and `token` parameter in `scripts/ouranix_tcp.py` / `ouranix tcp --token`).
- **Source-Available No-Sale License**: Updated `LICENSE` to `Ouranix Source-Available No-Sale License (v1.0)` — permitting unrestricted use (including commercial commissions & servers with full Output ownership) and strictly free redistribution of source/binaries while prohibiting paid distribution, competing products/services, and trademark misuse, with explicit Minecraft/third-party asset exclusion, 30-day termination cure, and sublicensable contributor grant. Unified all `"Open Source"` branding in startup logs and UI badges to `"Source-Available"`.

### Reliability & Correctness
- **Bounded Voxel Operations (`src/ops.rs`, `src/ops_geom.rs`)**: Added overflow-safe coordinate validation and volume caps on `fill_box`, `voxel_box`, `voxel_ring`, and `replace_blocks`.
- **ABBA Deadlock Elimination (`src/library.rs`, `src/mcp.rs`)**: Eliminated lock-order inversion between `ouranix_template(action="save")` and `paste`/`scatter` by snapshotting the staged world and releasing `world`/`mods` locks before acquiring `library.write`.
- **Panic Isolation & Poison-Free Locks (`Cargo.toml`, `src/server.rs`, `src/tcp_weak.rs`, `parking_lot`)**: Switched release profile from `panic = "abort"` to `panic = "unwind"`, added global panic-recovery middleware on HTTP/MCP and Pure-TCP request handlers, and migrated all shared `RwLock` / `Mutex` locks globally to `parking_lot` so a recovered panic never poisons locks into a 500 cascade.
- **Pure-TCP DoS Hardening (`src/tcp_weak.rs`)**: Replaced unbounded `lines.next_line()` with bounded `take(4 MiB)` pre-allocation line reading, `300s` idle read / `30s` write timeouts, and a `Semaphore(64)` concurrent connection cap (`FRAME_TOO_LARGE` / `IDLE_TIMEOUT` / `TOO_MANY_CONNECTIONS`).
- **Off-Lock Heavy Upload Parsing (`src/import_world.rs`, `src/server.rs`)**: Moved `api_voxel_bin`, `api_import_schematic`, and `api_inspect_schematic_header` into `tokio::task::spawn_blocking` with off-lock OVOX / NBT decompression & parsing, cumulative OVOX box volume caps (`32M` voxels), and lowered `1 GiB` upload caps to `256 MiB`.
- **No Silent Unknown Structure Kinds (`src/ops.rs`)**: Unknown `build_structure` `kind` values now fail loudly before opening an Undo transaction and include Levenshtein typo suggestions (`Did you mean ...?`).
- **Hardened Weak Export Gate (`src/weak_mode.rs`)**: Removed `bypass_craft_gate` from AI tool schemas and gate enforcement (humans can always export directly from Ouranix Studio UI).

### Weak Mode & Geometry
- **Universal Hill-Crest Terrain & Occlusion Gate**: Fixed `hill` plateau crest depressions, added `TERRAIN_OCCLUDING_BUILD` hard gate, `assert_craft_pass()`, and fail-loud `export(check=True)` in Pure-TCP Weak SDK (`scripts/ouranix_tcp.py`).

### Modularity, Token Efficiency & Frontend Split
- **MCP Tool Schema Compression (`src/mcp/manifest.json`)**: Replaced 114 KB Rust JSON-macro source with a cached `OnceLock` 54 KB compact `manifest.json` (`-52%` source, `-41%` wire schema tokens across all 49 tools without dropping any tool or parameter).
- **Removed Hardcoded Gothic Preset Relic (`src/ops_gothic.rs`)**: Deleted 109 KB of banned cathedral presets, retaining only generic `op_sky_island` inside `src/ops.rs`.
- **Rust Subsystem Modularization**: Split monolithic files into clean module trees: `src/mcp/` (7 modules), `src/vision/` (`core.rs` + `arch.rs`), `src/gpu/` (`mod.rs` + 4 external `.wgsl` shaders), `src/server/` (`mod`, `security`, `api_assets`, `api_world`, `api_mcp_ws`, `tests`), `src/affordance/` (`mod` + `hero_data`), and `src/micro_details/` (`mod`, `catalog_data`, `cluster_perturb`).
- **Zero-Build Native Frontend Split (`web/`)**: Split 421 KB single-file `web/index.html` into pure HTML (`web/index.html`, 112 KB), `web/studio.css` (44 KB), and native ES module `web/js/studio.js` (256 KB) with zero Node.js / Vite / npm build overhead.
- **Single-Source-of-Truth & Slimmed Skills (`skills/`)**: Deduplicated 18 copied skill scripts/refs via `skills/_shared/` + `scripts/build_skills.py --check`, and trimmed flagship & style `SKILL.md` + playbook prompts by `43.5%` (183 KB → 103 KB) with zero lost craft rules or safety redlines.

### Documentation, CI & Tests
- Added cross-platform GitHub Actions CI (`.github/workflows/ci.yml`: Windows + macOS `check`, `test`, `clippy`, `build_skills.py --check`, Python syntax check).
- Added `SECURITY.md`, `CONTRIBUTING.md`, `ARCHITECTURE.md`, `CHANGELOG.md`, slimmed `README.md`, and deduplicated offline Ore UI manual (`web/manual.html` + `docs/MANUAL.md`).
- Expanded unit & black-box integration test coverage (`104` unit + `3` live-binary integration tests in `tests/cli_and_server_integration.rs` plus `scripts/e2e_release_suite.py`).

## [1.2.3] — Alive-Silhouette Weak Engine
- Added CIELAB `palette_harmony`, `hall_box` porch/jetty/balcony gray-space builders, `sculpt_stream`, `soften_edges`, 5 Liveliness Gates, and 3-panel ASCII skyline preview.

## [1.2.2] — Mojang 3D Baked Models & Pure-TCP Weak Engine (`:7861`)
- Fixed WebGL2 & raycast rendering for `grindstone`, `ladder`, `sugar_cane`, `bamboo`, and complex non-full blocks.
- Launched zero-MCP Pure-TCP NDJSON Weak engine (`:7861`) sharing live Ouranix Studio 3D viewport state.

## [1.2.1] — Zero-Sample Weak Mode & Material-Neutral Builders
- Introduced 13-tool Weak Mode (`?profile=weak`), harmonized roof palettes, roof poke-through guard, and `garden_path` roof-protection.

## [1.1.4] — Custom Botanical Trees & Organic Landscape Engine (`src/botanical.rs`)
- Added 16 true-skeleton tree species, Taihu rockeries, multi-tier waterfalls, garden paths, and bridges while strictly preserving the 49-tool flagship MCP surface.

## [1.1.3] — Semantic Interior Furnishing, Ouranix Studio 3D Audit Overlay & Persistent Config
- Added 6 semantic room furnishing groups, 3D audit defect wireframes with one-click auto-seal, atomic `ouranix_config.json`, and built-in offline Ore UI `/manual`.

## [1.1.2] — Zero-Word-Pool Stochastic Prompt Perturbation & Orthogonal Physical Dice
- Added default-ON `perturb_prompt` chunk slots, 4D physical coordinate dice with conflict locks, Ouranix Studio intensity slider, and seeded MMR `study_cluster`.

## [1.1.1] — Three-Tier Tree One-to-Many Invariant Induction & Scale-Proportional Chinese Eaves
- Added `study_cluster`, `study_library_cluster`, and `family_cluster_summary` (MMR diverse exemplars with `raw_voxels_omitted: true`, inducing `shared_invariants` & `variation_axes`).
- Built engine-native scale-proportional eave tiers (`small_thin_eave` / `medium_single_rafter` / `large_five_layer`) into `east_asian_roof` and `cruciform_xieshan`.

## [1.1.0] — Morphogen Interdisciplinary Cognitive Engine & Complete 3-Tier Catalog
- Added declarative `morphogen_spec` compiler, 16 cross-civilization prototypes, `audit_perception` (Gestalt metrics, silhouette IoU, scale anchors), Kevin Lynch 5-elements `survey_map`, and complete 7-dim L1 (246 affordances) + 357-atom L2 tree.

## [1.0.10] — Airtightness Enclosure Auditor, Self-Contained Custom Heads & Opt-In AI Resource Pack
- Added `audit_enclosure` / `audit_leaks` + `auto_seal_roof` / `auto_seal_seams`, watertight East-Asian curved roofs, zero-cache WebGL2 custom player head hot-reload, and opt-in AI-painted HD resource pack block textures.

## [1.0.9] — Macro / Meso Large-Building Compiler & 18-Technique Hillside Grounding
- Added L0.5 site slope constraints & 18-technique hillside grounding solver, greybox-to-detailed `macro_massing` / `cga_facade` / `multi_wing_roof`, curved urban parcel fabric, macro audit, and 4-scale multiscale camera.

## [1.0.8] — 3D Layered Custom Player Heads & 368-Dim Bilingual Hybrid Vector Search
- Added zero-preset opt-in 3D layered custom player heads (`faces` + `hat_faces`), 300+ multi-civilization micro-details, and 368-dim bilingual hybrid vector search.

## [1.0.0 – 1.0.4] — CIELAB Gradient Painter, Display Entities, Design Variants, Fluids & Text Audit
- Added perceptual CIELAB hex gradient solver & baked-AO painter, Axiom-grade brush masking & 3D smooth/melt, opt-in Display Entity studio, A/B design variants with wipe compare, sloped fluids, animated `.mcmeta` textures, `text_audit` + ASCII views, and vanilla baked 3D block models.

## [0.10.0 – 0.13.1] — Render Studio Pro, Multi-Version MC 26.3, Resource Packs, GLB, BOM & Lego Blueprints
- Added MC 1.20.1/1.21.1/1.21.11/26.3 + Litematica v7 multi-version support, Mod `.jar` (NeoForge/Fabric/Forge) 3D models, persistent Asset Library, in-place Anvil patching, offline 3D Showcase `.html`, Lego-style Layer-by-Layer Blueprint `.html`, GLB export, Survival BOM, Auto-Build Datapack, real-time 3D Clipping Plane, Custom Resource Pack hot-swap, Vanilla MC Shader verification, and 1.62 first-person interior walkability auditing.
