# Brand Lineage, License Continuity & Public History (`docs/BRAND.md`)

> **Summary**: Names changed as the architecture changed, while authorship, copyright ownership, and backward compatibility did not. Legacy `ouranos_*` aliases, `.ouranos` saves, and `X-Ouranos-Token` headers continue to work.

This document consolidates the project's naming history, license transitions, and reasons why certain pre-`v1.3.0` tags, release archives, and early demo videos were removed — so technical buyers, server operators, and legal reviewers do not have to piece the timeline together across multiple repositories.

---

## 1. Timeline & Architecture Stages

| Name | Timeframe / Git Anchor | Architecture Stage | License & Disposal |
| --- | --- | --- | --- |
| **`MCVoxelAI`** *(predecessor research)* | Pre-`2026-12` ([`ChthollySeniorious1105/MCVoxelAI`](https://github.com/ChthollySeniorious1105/MCVoxelAI)) | 4 generations of 3D voxel diffusion models (`GeoVAE3D`, `GeoDiT3D-B`, `VoxelPainter3D`) | Published separately as an **MIT** postmortem explaining why 3D diffusion was abandoned for deterministic compilation. |
| **`Ouranos`** (`v1.0.10`–`v1.2.4`) | `2026-12-03` – `2026-12-05` (`f74500a`–`ab221f7`) | Initial public Rust voxel compiler + MCP + WebGL2 Studio | Early source-available license. Release packages `<= v1.2.4` included a pre-extracted Mojang `assets/atlas.png`; those release archives and `<= v1.2.4` tags were **permanently deleted** on `2026-12-05` (`fb3ca9d`, `v1.2.5`) after switching to a clean-room procedural atlas + local user `.jar` extraction. Git commits back to `f74500a` remain intact. |
| **`Artismix`** | `2026-12` *(brief interim)* | Zero-VRAM WebGL2 Studio product concept | Interim product name only; never published as a separate open-source repository. |
| **`Ouranix`** (`v1.2.4` rebrand → `v1.3.0` AGPL → present) | `2026-12-05` rebrand (`a187b20`); `2026-12-06` AGPL (`c21b868`, `v1.3.0`); `2026-12-09` Sec. 7 (`a0329ca`) | Deterministic Rust MCP/Pure-TCP engine, independent `bench/verify.py` verifier, embedded Three.js WebGL2 Studio | **`GNU AGPL-3.0-or-later`** from `v1.3.0` onward, plus explicit **AGPL Section 7 Additional Permissions** (`LICENSE`) exempting all user-created builds, saves, schematics, renders, and exported HTML/datapack outputs from copyleft. |

---

## 2. Direct Answers to Due-Diligence Questions

### Did IP ownership change across renames?
**No.** The repository (`Ouranos` → `Ouranix`, automatically redirected via GitHub 301) has remained under the same sole maintainer (`ChthollySeniorious1105`) and public GitHub contributor history from commit `f74500a` onward. Every contributor PR is recorded in git history and GitHub PR logs.

### Is the transition to `GNU AGPL-3.0-or-later` valid, and what about user outputs?
**Yes.** On `2026-12-06` (`c21b868`, tagged as `v1.3.0`), the sole author relicensed the codebase from the initial source-available terms to `GNU AGPL-3.0-or-later`. On `2026-12-09` (`a0329ca`), Section 7 Additional Permissions were appended directly to [`LICENSE`](../LICENSE) confirming that all user-created worlds, `.litematic` / `.schem` / `.mca` exports, renders, and HTML/datapack outputs remain 100% owned by their creators for commercial or non-commercial use.

### Why are older release archives, tags, or videos missing?
Each removal had a specific hygiene or compliance reason — not a history wipe:
- **`<= v1.2.4` release bundles and tags**: Permanently removed on `2026-12-05` (`fb3ca9d`) because they bundled a pre-extracted `assets/atlas.png` derived from Minecraft client assets (see [`docs/PROVENANCE.md`](PROVENANCE.md)). `v1.3.0` is the first clean-room, AGPL-licensed public release baseline.
- **Unstable `-test.N` pre-releases and orphaned tags (e.g. `v1.6.5`)**: Periodically pruned from GitHub Releases to avoid users downloading broken or unbuilt test packages; stable milestones remain archived in [`CHANGELOG.md`](../CHANGELOG.md) and git history.
- **Unavailable early Bilibili video links**: Removed from docs (`42c9d68`) after those early videos were taken offline, so visitors do not hit broken links.

### Is there unaudited third-party code or bundled Mojang artwork?
**No.**
- **Third-party dependencies**: Every compiled Rust crate (resolved from `Cargo.lock`) and vendored MIT Three.js file is inventoried automatically in [`THIRD_PARTY_NOTICES.md`](../THIRD_PARTY_NOTICES.md) (`python scripts/generate_notices.py`) and checked by `cargo deny` / `cargo audit` in CI.
- **Mojang textures**: Zero Mojang pixels, sounds, models, or `.jar` files exist in git or release archives (`scripts/check_docs_sync.py` enforces this in CI). See [`docs/PROVENANCE.md`](PROVENANCE.md) for the exact local `.jar` extraction and clean-room fallback rules.

### Do legacy Ouranos integrations still work?
**Yes.** Existing `.ouranos` saves, `ouranos_*` MCP tool aliases, `ouranos_config.json`, `X-Ouranos-Token`, and `ovox_studio.py` remain backward-compatible.
