# Changelog

All notable releases of **Ouranix** are summarized here.

> **Release channel note**: Unstable pre-release archives (`vX.Y.Z-test.N`) are pruned periodically from GitHub Releases to avoid accidental downloads, while stable milestones and version history remain recorded in this file and in git tags.

## v1.8.3 (2026-12-13)

- **Native Reference-Vision Workflow in Shared & Minimal Skills (`skills/`)**:
  - Updated `skills/_shared/reference-vision-protocol.md` (injected into `ouranix_architect_{survival,color,complex}`) with the `v1.8.0` native visual loop: live `preset="palette_sheet"` swatch picking, greybox `preset="ref_compare"` same-frame side-by-side + adjustable `overlay_alpha` overlay with `>= 3` asymmetric `landmarks` and `mirror_detected` anti-mirror checking, `preset="bay_corner_sample"` + `preset="walkthrough_3pt"` review stages, and `masonry_coursing` / `weathering_causes` weathering handoff.
  - Added the concise native reference-vision & live swatch closed loop directly into single-file `skills/ouranix_minimal/SKILL.md` (`~6 KB`, retaining zero aesthetic dogma and zero reference-book routing).
- **Modernized Legacy Manuals & Bilingual Web i18n (`web/manual.html`, `web/ts/manual.ts`, `web/ts/i18n_en.ts`, `docs/MANUAL.md`)**:
  - Upgraded the built-in Studio Web Manual (`/manual`) and full Markdown technical manual (`docs/MANUAL.md`) to `v1.8.x`: added `ouranix connect` one-command MCP/Skill setup and `ouranix update`, documented the 48-function Rhai programmable geometry kernel, `palette_sheet` / `ref_compare` / `bay_corner_sample` / `walkthrough_3pt`, `masonry_coursing` / `weathering_causes`, the 4 hard system-safety redlines + Studio one-time `approval_token` appeal gate, `v1.8.2` authentic vanilla/mod 3D rendering & camera-anchored minimap, fixed `docs/MANUAL.md`'s 51-tool count (`ouranix_design_choice`), fixed legacy Q7 hard-gate wording & `375` micro-detail count, added `APPEAL_TOKEN_REQUIRED` / `TIMEOUT` error codes and offline `BlockLight` non-goal FAQ, and synced 123+ English i18n translations.
- **README Direct Links to Standalone Human Manual (`README.md`, `README.zh-CN.md`)**:
  - Added prominent links in the top navigation bar, Quick Start, and Community & Documentation sections pointing readers directly to the standalone offline Ore UI human quick-start manual (`docs/manual.html`).

## v1.8.2 (2026-12-12)

- **Mod 3D Model Engine Fixes (`src/mod_models/`, `src/mods/`, `src/mesher/`, `src/raycast/`, `src/gpu/`)**:
  - Preserved inverted Blockbench/Minecraft elements (`from[a] > to[a]`) with exact geometric face normals (`box_face_normal`) across WebGL2 OCH2 meshing, CPU/GPU WGSL raytracing, and GLB export, eliminating backface culling on hollow interiors such as `refurbished_furniture:*_lamp` inner shades and recessed CRT screens.
  - Added support for MrCrayfish `framework:open_model` (`"components": [...]`) and arbitrary element rotation angles, restoring full 3D models for `refurbished_furniture:computer` and other Framework open-model blocks.
  - Upgraded high-res (`>= 32px`, including non-square `128x64`) sprite-sheet UV cropping to exact pixel rectangles with 16×16 content-hash deduplication and raised sub-tile capacity (`MOD_CACHE_SCHEMA_VERSION = 3`), fixing corrupted/blurry UVs on furniture tables and thin strips; restricted non-foliage mod `tintindex` so lamps/tables are never biome-tinted green.
- **Authentic Vanilla Block Models & Textures (`assets/atlas_meta.json`, `src/base_atlas.rs`, `src/resource_pack.rs`, `src/palette/`)**:
  - **Lectern**: Added authentic 3-element Mojang `lectern.json` geometry (base + pedestal + `-22.5°` sloped desk across 4 facings) with dedicated `lectern_top/front/base/sides` tiles (bumping `ATLAS_EXTRACTOR_VERSION` to `v3` for automatic local `client.jar` re-extraction).
  - **Flower Pot & Potted Plants**: Replaced single-box `flower_pot` with Mojang's 5-element hollow pot walls + inner `dirt` cube (plus crossed plant sprigs for `potted_*`), fixing top-hole backface culling.
  - **Azalea / Flowering Azalea**: Removed full-cube `azalea_leaves` fallback; added Mojang's `template_azalea.json` hanging foliage skirt (`y=5..16`) + crossed `azalea_plant` stem model and dedicated tiles.
  - **Buttons**: Split `*_button` out of `PressurePlate` into `BlockShape::Button { face, facing, powered }` with exact `6×2×4` (`6×1×4` powered) floor/wall/ceiling geometry across mesher, CPU raycast, and GPU WGSL.
  - **Iron Door & All Vanilla Doors**: Allocated dedicated `*_door_top` / `*_door_bottom` tiles for `iron_door` and all 16 other vanilla doors with authentic `half`/`hinge`/`open`/`facing` baked geometry and alpha-cutout upper windows.
  - **Honey Block**: Removed `honeycomb_block` fallback; added translucent 2-box `honey_block.json` outer shell (with adjacent-honey seam culling) + suspended `14×14×14` inner core.
- **Studio Minimap & Documentation**:
  - Updated Studio satellite minimap overlay (`drawMinimapOverlay`) and click-to-teleport (`teleportFromMinimap`) to anchor on `camera.position.x/z` (with a subtle camera heading FOV cone) instead of `controls.target`.
  - Updated L3 blind evaluation stats across `BENCHMARK.md`, `README*.md`, and `TODO.md` to **203 valid votes** (`12` unique browsers / `13` IP hashes / `20/20` tasks; `DeepSeek Flash 5 : 198 Gemini 4 Neon Xhigh`, `2.5%`, Wilson 95% CI `[1.1%, 5.6%]`, Bradley-Terry `684.6` vs `1315.4 Elo`) and recorded offline BlockLight propagation as an intentional non-goal in `TODO.md`.

## v1.8.1 (2026-12-12)

- **Native-First Tool Priority Across Skills (`skills/`)**:
  - Updated `skills/ouranix_minimal/SKILL.md` (`3.93 KB`), `skills/_shared/ouranix-mcp-playbook.md`, the 3 flagship skills (`survival` / `color` / `complex`), and `skills/_template/SKILL.md` to explicitly prioritize native Ouranix MCP tools and `ouranix_eval_sculpt` (Rhai) over writing local Python scripts for voxel generation, `.litematic`/NBT writing, or image comparison, keeping `OuranixCanvas` as an optional fallback only for mega-scale batch pipelines (`ouranix_weak` Pure-TCP workflow unchanged).
  - Indexed the `v1.8.0` native presets (`palette_sheet`, `ref_compare`, `walkthrough_3pt`, `bay_corner_sample`) and physical weathering (`masonry_coursing`, `weathering_causes`) directly inside `ouranix_minimal` and `ouranix-mcp-playbook.md`.
- **Standalone Ore UI Human Quick-Start Manual (`docs/manual.html`)**:
  - Added a fully self-contained, engine-independent single-file Minecraft Ore UI guide covering only human-operated steps (unpack & keep terminal alive, vanilla `client_jars/` textures, `ouranix connect` + AI selective skill installation from `Skills-All.zip`, pixel SVG 6-step workflow diagram, Studio `Alt+Click` pins & human appeal approval, export decision helper, SSH/LAN remote access with collapsible ops details, and troubleshooting/updates).

## v1.8.0 (2026-12-12)

- **Live Visual Block Palette Swatch Sheet (`ouranix_capture_camera(preset="palette_sheet")`)**:
  - Generates a labeled contact-sheet PNG at runtime directly from the active `atlas_rgba` (local Minecraft `client.jar`, custom HD resource packs, loaded Mod JARs, or procedural fallback — zero copyrighted textures tracked in Git), grouped by perceptual hue family (`neutral_stone`, `warm_wood_sand`, `red_terracotta`, `green_copper`, `blue_slate`, `purple_plum`), sorted dark→light (`L*`) and smooth→rough, with MC version filtering and structured JSON metadata (`entries`, `families`, `lab_l`, `roughness`, `hex`).
- **Same-Frame Reference Comparison & Landmark Alignment (`ouranix_capture_camera(preset="ref_compare")`)**:
  - Auto-matches the reference image aspect ratio (with EXIF orientation decoding and `io_guard` path/bomb protection), renders both a `side_by_side` comparison and an adjustable `alpha_overlay` (`overlay_alpha`, default `0.45`), and evaluates optional structured `landmarks` to return pixel & normalized offsets (`landmark_deltas`), horizontal ordering checks (`horizontal_order_warnings`), and mirror-flip detection (`mirror_detected`).
- **Physical-Cause Architectural Weathering & Staggered Masonry Coursing (`ouranix_replace_blocks`)**:
  - Added `src/color_gradient_weathering.rs` with two deterministic, atomic-undo surfacing modes:
    - `masonry_coursing`: horizontal band-segmented material runs with vertical half-bond stagger, connected-component `max_cluster_run` cap breakup, and primary facade continuity preservation (`base_field_ratio`).
    - `weathering_causes`: 3D voxel geometry-driven masks for `damp_base` (ground-contact capillary wicking), `window_drip` (framed window/aperture sill runoff), `eave_shadow` (under-overhang & concave AO darkening), and `corner_wear` (exposed convex quoins & parapets), reporting `cause_hits`, `before_max_cluster_run`, `after_max_cluster_run`, and `tier_mean_luma`.
- **Player-Eye Walkthrough & Single-Bay Prototyping Presets (`ouranix_capture_camera`)**:
  - Added `preset="walkthrough_3pt"` (1×3 `1.62m` eye-level strip: Arrival/Entrance → Corner Transition → Interior/Courtyard Lookback with ray-clearance anti-occlusion) and `preset="bay_corner_sample"` (1×2 close-up prototyping board: Single Bay front elevation + 45° Exterior Corner).
- **Rendering, Skills & Cross-Platform CI Fixes**:
  - Fixed leaves and alpha-cutout full-cube face culling across `mesher/lod`, GPU `raycast.wgsl`, CPU DDA raycast, and mod-compat palettes so foliage never drops interior faces.
  - Softened aesthetic rules across all 13 skills, reinforced the 4 hard system-safety redlines (`禁止 / MUST NOT`), promoted a 3-line coordinate/stair/slab cheat sheet, and added the ~3 KB `skills/ouranix_minimal/SKILL.md` pure-tool contract for frontier models.
  - Fixed Linux/macOS clippy `IsTerminal` import guard (`#[cfg(windows)]` in `src/launcher.rs`) and Linux `ETXTBSY` / ephemeral port flakes in `tests/portable_integration.rs`.

## v1.7.0 (2026-12-11)

- **BREAKING: Retired Public `?profile=weak` MCP Entrypoint (`HTTP 410 Gone`) & Scoped `full` Profile**:
  - Public HTTP/SSE endpoints (`GET/POST /mcp?profile=weak`, `GET /sse?profile=weak`, `POST /messages?profile=weak`) now return **`410 Gone`** (`PROFILE_WEAK_REMOVED`) with JSON migration guidance pointing to default `/mcp` (`progressive`, 15 tools: 14 core + `ouranix_discover_tools`) + `skills/ouranix_weak/SKILL.md` or Pure-TCP `:7861`; CLI `--profile weak` exits cleanly with code `2` and migration guidance.
  - Marked `?profile=full` as **`legacy/debug only`** and removed it from Quick Start; removed `start_ouranix_weak.{bat,sh,command}` from repo root and release archives; archived the legacy 14-tool schema into [`bench/fixtures/weak_profile/`](bench/fixtures/weak_profile/README.md) (eval-only).
  - Kept `skills/ouranix_weak/SKILL.md` (prompt layer) and Pure-TCP `:7861` (`scripts/ouranix_tcp.py` / `ouranix tcp`) intact for scripted and benchmark workflows.
- **Programmable Geometry DSL & Deterministic Rhai Budget (`ouranix_eval_sculpt`)**:
  - Added `src/ops_geom/rhai_arch_fns.rs` registering 17 Rhai architectural & SDF functions (`mirror_x/z/xz`, `radial_set`, `repeat_linear`, `bezier3`, `bezier_tube`, `polygon_fill`, `revolve`, `hollow_revolve`, `loft_y`, `sd_box/sphere/cylinder/torus/capsule`, `smin`, `smax`) with blockstate orientation transforms, plus `part_id`, `replace_part`, and `auto_resolve` support so capable models can write arbitrary geometry beyond the 33 preset primitives.
  - Added `deterministic: true` (`timeout_ms: 0`) instruction/block-budget-only execution (defaulted in `ouranix replay`), recorded `budget_mode`, `max_operations`, `operations_executed`, `max_blocks`, and `timeout_ms` in receipts, and separated `TIMEOUT` from `FAIL`.
- **Skill Lightening, `physical_only=true`, and Studio One-Time Token Human Appeals**:
  - Downgraded rigid aesthetic numeric proxies (`silhouette_tiers >= 3`, `footprint_boxiness <= 78%`, `overhang >= 6%`, etc.) in `skills/` from hard laws to optional weak-model defaults; added `physical_only: true` on `audit_craft` to check physical invariants without style-proxy advisories.
  - Added `ouranix_inspect_region(mode="appeal_audit")` (`request` / `await` / `resolve` / `status` / `clear`): suspected false-positive blocking defects require `>= 2` multiview PNG renders (or `>= 1` `turnaround`/`multiscale`/`ortho` contact sheet) and an explicit **Ouranix Studio human click** that mints a one-time CSPRNG `approval_token` bound to `(decision_id, world.revision)`. Direct agent `resolve` calls without a valid Studio-minted token (including bare `human_confirmed=true`) and MCP `ouranix_design_choice(action="answer")` bypasses are strictly rejected; redeemed waivers expire immediately if any voxel is modified.
- **20-Task L3 Blind Evaluation Web App & Reproducible WebP Renders (`scripts/blind_eval_web.py`)**:
  - Added standalone zero-dependency L3 blind voting web server (`scripts/blind_eval_web.py`, not bundled into release archives), 40 uniform zero-watermark daytime renders compressed to WebP (`2.20 MiB` total vs `15.20 MiB` PNG) with reproducible `renders_blind/manifest.json` SHA-256 manifests, one-vote-per-browser HttpOnly cookie (`409`), salted SHA-256 IP hash ballot cap (`429`), sliding-window rate limit (`429`), live Wilson 95% CI + Bradley-Terry leaderboard, `eval_agents.py --pairwise` JSONL export, and explicit product-configuration comparison scope disclosures.
- **Release Packaging Streamlining**: Release skill packaging now ships ONLY `Ouranix-v1.7.0-Skills-All.zip` alongside the 3 portable platform bundles (`win64`, `linux-x64`, `macos-universal`).
- **Provenance & Demo**: Added [`docs/BRAND.md`](docs/BRAND.md) (brand & license continuity) and [`scripts/demo_audit_fix.py`](scripts/demo_audit_fix.py) (30-second broken -> 3-step fix -> verify demo).

## v1.6.8 (2026-12-10)

- **Verifier & Engine L0 Calibration (`40/40` agreement)**:
  - Fixed `bench/verify.py` `material_family()` to perform two-stage stripping (shape suffixes such as `_stairs`/`_slab`/`_wall` first, then material forms `_bricks`/`_tiles`/`_planks` with plural normalization), eliminating false palette-fragmentation failures on `stone_bricks` + `stone_brick_stairs` and similar families.
  - Fixed `bench/verify.py` `vertical_tower_landmark` to cluster crown voxels into 26-connected components before measuring span, eliminating false failures on twin-tower gatehouses while keeping flat-roof guards intact.
  - Aligned Rust engine (`src/enclosure/attachments.rs`, `src/weak_mode/heuristics.rs`, `src/craft_eval/spatial.rs`) with `bench/verify.py` on hanging-lantern anchoring, hillside `ground_y` estimation, elevated machinery ledges, and exterior porch exits (`40/40` L0 agreement across `Gemini 4 Neon Xhigh` and `DeepSeek Flash`).
  - Re-evaluated `LOCAL_MATERIAL_NOISE` from bare per-chunk block counts to a composite metric combining structural material family count (excluding interior props/lights) and spatial continuity (`material_continuity_pct`), cutting false advisories across the 40-build benchmark from `38/40` to `1/40`.
- **Module Splitting & Repo Hygiene**:
  - Split `src/craft_eval/fixer.rs` (`2,104` lines) and all 8 remaining `> 100 KB` Rust files (`studio_render`, `world`, `micro_details/catalog_data`, `projects`, `mesher`, `morphogen`, `affordance/hero_data`, `mcp/tool_camera`) into focused submodules (`0` `.rs` files `>= 100 KB`).
  - Removed orphaned `v1.6.5` tag (which had no release archive) and added explicit product boundaries in READMEs.

## v1.6.7 (2026-12-10)

- **CLI Updater (PR #5)**: Added interactive `ouranix update` subcommand targeting official upstream Releases with SHA-256 verification.
- **Engine, Audit & Terrain Fixes**:
  - Enforced upper-floor reachability as a blocking defect; added livable stairs and medieval styling fixes for `hall_box`.
  - Fixed `audit_interior` default room cap truncation, organic hill relief-scaled erosion, `terrain_brush` grass/erode handling, `eval_sculpt` noise overloads, camera `yaw` orbit, `interior_staircase` carve safety, exact `undo` voxel counts, and junction cavity sealing.
- **Docs & Skills**: Replaced non-actionable skill slogans with concrete voxel/tool rules, removed unavailable video links, added `docs/FAQ.md`, and tightened repository prose.

## v1.6.6 (2026-12-10)

- **Cargo Workspace & Modularization**: Extracted 3 cycle-free crates (`crates/ouranix-core`, `crates/ouranix-io`, `crates/ouranix-mcp`), split 12 legacy mega-files, and added `--cfg loom` concurrency verification + ascending lock-order runtime guards.
- **Security & Reliability**: Switched remote API auth to header-only + one-time exchange (deprecated `?token=` query), removed production PNG panics and swallowed critical `Result`s, added lossless passthrough for unknown block-entity NBT, guarded 2M-block undo/dry-run paths, fixed Copycat mirror transforms, added `RAYON_NUM_THREADS=1` vs `16` determinism proof and `.ouranix` `v1`–`v5` migration fixtures.
- **Community Contribution Directories**: Added `showcase/`, `repro/`, `tasks/`, `skills/`, and `bench/reports/` with templates and CI existence guards.

## v1.6.4 (2026-12-10)

- **Gate & Transaction Hardening**: Closed HTTP weak-profile export bypass (`ouranix_export_litematic` / `.schem`), made Pure-TCP `pipe` rollback atomic with undo-depth guards, fixed `world_id` routing in TCP sculpt/palette tools, stopped silent profile escalation on domain filters, and separated `-test.N` pre-release channel from stable releases.

## v1.6.3 (2026-12-09)

- **Bilingual Studio & Legal Clarity**: Added live zh-CN / English switching across Studio, embedded manual, and READMEs; added GNU AGPL-3.0 Section 7 Additional Permissions in `LICENSE` exempting user-created outputs; clarified Three.js WebGL2 viewport vs `wgpu` 4-pipeline compute split and 32-core/128GB benchmark workstation hardware.

## v1.6.2 (2026-12-09)

- **Benchmark & Verifier v1.2**: Upgraded `bench/verify.py` to v1.2 (hillside plinth, glass/arcade, tall-furniture, and bridge-river fixes + anti-Goodhart tests) and reconciled two-arm `suite_v1` evaluation reports (`Gemini 4 Neon Xhigh` and `DeepSeek Flash`).

## v1.6.1 (2026-12-09)

- **East-Asian Roofs & Skill Suite**: Fixed `east_asian_roof` `jiangnan_ink` palette/ridge scaling, improved `progressive`/`ouranix_discover_tools` schema clarity, published 20/20 `suite_v1` blind eval packages, and restored the 12-skill suite with web reference research and user-requirements-first priority.

## v1.6.0 (2026-12-09)

- **MCP Contract Registry & Safety Envelope**: Introduced single-source Rust `ToolContract` registry (`annotations`, `outputSchema`, `<= 2 KB` single-kind `discover_tools` sub-schemas), `MutationEnvelope` (`op_id`, `dry_run`, `expected_revision`), `ouranix connect --smoke` onboarding, 5-minute Studio tutorial, public Verify CLI/SVG badge generator, and reproducible `1M` / `10M` voxel benchmarks.

## v1.5.x (2026-12-07 — 2026-12-09)

- **`v1.5.10`–`v1.5.12`**: Disabled default heuristic craft grades in favor of neutral defect-budget cards, added persisted `RefSpec` / `visual_hull` pose gates, and fixed Studio Adopt lock lag.
- **`v1.5.7`–`v1.5.9`**: Added engine-side design branches (`ouranix_design_choice` + Studio tray), independent `bench/verify.py` verifier + frozen 20-task `suite_v1` rubric, atomic `audit+see`, and `512×512` enclosure parity.
- **`v1.5.4`–`v1.5.6`**: Eliminated all production `.unwrap()` calls with CI guard, added NaN/Inf guards, `ouranix doctor`/`diag`/`replay`, structured MCP error codes, and clean-room lighting/atlas fallback.
- **`v1.5.0`–`v1.5.3`**: Introduced default `progressive` MCP (`15/51` tools), Create/Copycats+ sub-voxels, named part isolation, `ouranix connect` CLI, local Studio wizards, crash recovery, `ouranix_fix`, and EULA onboarding.

## v1.4.x (2026-12-07)

- Single-binary portable releases for Windows, Linux, and macOS with embedded web assets (`v1.4.4`), MCP spec error codes, exact world stats, pedestal-free exports, spatial constraints, `1.21.5`–`26.3` block/entity support, GPU atmosphere & camera path export, and SHA-256 atlas caching.

## v1.3.x (2026-12-06)

- **First `GNU AGPL-3.0-or-later` open-source release baseline** (`c21b868`, clean-room zero-Mojang-textures build). Earlier `v1.0.10`–`v1.2.4` source-available releases and `<= v1.2.4` tags were permanently removed after purging Mojang `assets/atlas.png` (`fb3ca9d`); full naming and license continuity is documented in [`docs/BRAND.md`](docs/BRAND.md) and [`docs/PROVENANCE.md`](docs/PROVENANCE.md).
- Featured strict zero-`unsafe-inline` script CSP, 14-tool weak-model Pure-TCP channel, watertight enclosure & structural physics audits, and clean-room CI E2E smoke tests.
