# Asset & Binary Provenance

This document records the origin of bundled assets, texture handling across release versions, third-party code provenance, and local-only network behavior for **Ouranix**. For full naming history (`Ouranos` → `Artismix` → `Ouranix`), license transitions, and why pre-`v1.3.0` tags/bundles were deleted, see [`docs/BRAND.md`](BRAND.md).

## 1. Minecraft Block Textures (Zero-Mojang-Pixels Policy)

- **`v1.2.4` and earlier**: Earlier release bundles included a pre-extracted `assets/atlas.png` texture sheet generated from Minecraft client assets. Those `v1.2.4` and earlier releases and tags have been **permanently deleted from public distribution**, and `assets/atlas.png` has been purged from the public repository history.
- **`v1.2.5` and later**: Ouranix repositories and release packages ship **ZERO Mojang copyrighted pixel/texture image files, sounds, models, or `.jar` binaries**.
  - **Clean-room procedural fallback + calibration metadata**: `src/base_atlas.rs` synthesizes a clean-room procedural 16×16 pixel-art atlas in memory. Its palette is calibrated from `assets/atlas_meta.json`, which stores block IDs, tile grid slots, and per-block mean RGB color swatches (`[r, g, b]`, average color metadata only, with zero pixel grids or copyrighted artwork).
  - **Local client upgrade (on the user's own machine)**: If the user already owns a legitimately installed Minecraft Java Edition client `.jar`, Ouranix extracts block textures locally in priority order: (1) explicit `--mc-jar <PATH>` / `OURANIX_MC_JAR`, (2) the dedicated drop-in `<ouranix_root>/client_jars/` folder (pre-created empty and `.gitignore`d), (3) local cache `assets/atlas.png` (validated against `assets/.atlas_jar_stamp`), and (4) standard launcher installations (size-capped at 128 MiB via `io_guard`). When none is found and Ouranix falls back to the clean-room procedural atlas, the CLI and Ouranix Studio display a non-blocking reminder modal pointing to `client_jars/` with live upload/rescan support. Extracted pixels and user JARs remain local (`assets/atlas.png`, `assets/.atlas_jar_stamp`, and `client_jars/` are `.gitignore`d and blocked from Git and Release bundles by `scripts/check_docs_sync.py`).
  - **Offline extraction utility**: `scripts/extract_mc_atlas.py` is provided solely for local personal use against a user-owned Minecraft client `.jar`.

## 2. Third-Party Open-Source Components

- **Frontend (`web/vendor/`)**: `three.module.min.js` and `OrbitControls.js` are unmodified MIT-licensed Three.js files. Full copyright and MIT license text are preserved in [`THIRD_PARTY_NOTICES.md`](../THIRD_PARTY_NOTICES.md).
- **Rust Binary Dependencies**: All Rust crates compiled into `ouranix` are resolved from `Cargo.lock` and inventoried automatically in [`THIRD_PARTY_NOTICES.md`](../THIRD_PARTY_NOTICES.md) via `python scripts/generate_notices.py`.

## 3. Local-Only Network Guarantee

Ouranix is designed as a strictly offline, local-first tool with **zero telemetry, zero phone-home, and zero CDN requests**:

- Every Web UI asset (`/`, `/studio.css`, `/js/studio.js`, `/vendor/*`, `/assets/*`) is served locally from disk/RAM and locked down by a strict offline `Content-Security-Policy`.
- Static URL inspection of release binaries (`ouranix.exe` / `ouranix`) confirms zero analytics or external API calls. The only external host referenced in source (`textures.minecraft.net/texture/<hex>` in `src/custom_heads.rs`) is strictly opt-in when a user explicitly supplies an official Mojang skin texture URL/hash for a custom player head.
