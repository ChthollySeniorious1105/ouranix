# Asset & Binary Provenance

This document records the origin of bundled assets, texture handling across release versions, third-party code provenance, and local-only network behavior for **Ouranix**.

## 1. Minecraft Block Textures (Zero-Mojang-Redistribution Policy)

- **`v1.2.4` and earlier**: Earlier release bundles included a pre-extracted `assets/atlas.png` texture sheet generated from Minecraft client assets. Those `v1.2.4` and earlier bundles have been **withdrawn from public distribution**, and `assets/atlas.png` has been permanently purged from the public repository history.
- **`v1.2.5` and later**: Ouranix repositories and release packages ship **ZERO Mojang copyrighted textures, sounds, models, or `.jar` files**.
  - **Default out-of-the-box rendering**: `src/base_atlas.rs` synthesizes a 100% clean-room procedural 16×16 pixel-art atlas in memory from non-copyrightable block metadata (`assets/atlas_meta.json`: tile grid indices, block names, and mean RGB swatch hints).
  - **Local client upgrade (strictly on the user's own machine)**: If the user already owns a legitimately installed Minecraft Java Edition client `.jar`, Ouranix can extract block textures locally via `--mc-jar <PATH>`, `OURANIX_MC_JAR`, standard launcher cache detection, or dragging a Minecraft `.jar` / Resource Pack `.zip` into Ouranix Studio. Extracted pixels remain strictly local (`assets/atlas.png` is `.gitignore`d and blocked from Git and Release bundles by `scripts/check_docs_sync.py`).
  - **Offline extraction utility**: `scripts/extract_mc_atlas.py` is provided solely for local personal use against a user-owned Minecraft client `.jar`.

## 2. Third-Party Open-Source Components

- **Frontend (`web/vendor/`)**: `three.module.min.js` and `OrbitControls.js` are unmodified MIT-licensed Three.js files. Full copyright and MIT license text are preserved in [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md).
- **Rust Binary Dependencies**: All Rust crates compiled into `ouranix` are resolved from `Cargo.lock` and inventoried automatically in [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md) via `python scripts/generate_notices.py`.

## 3. Local-Only Network Guarantee

Ouranix is designed as a strictly offline, local-first tool with **zero telemetry, zero license-server phone-home, and zero CDN requests**:

- Every Web UI asset (`/`, `/studio.css`, `/js/studio.js`, `/vendor/*`, `/assets/*`) is served locally from disk/RAM and locked down by a strict offline `Content-Security-Policy`.
- Static URL inspection of release binaries (`ouranix.exe` / `ouranix`) confirms zero analytics or external API calls. The only external host referenced in source (`textures.minecraft.net/texture/<hex>` in `src/custom_heads.rs`) is strictly opt-in when a user explicitly supplies an official Mojang skin texture URL/hash for a custom player head.
