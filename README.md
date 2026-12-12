# Ouranix

**English** | [简体中文](README.zh-CN.md)

> **Release Channels**: GitHub Pre-releases (hyphenated tags) are the testing channel. Daily stable builds are posted in **QQ Group `1134551346`**, and GitHub `Latest` tracks promoted stable releases.

**A local Rust voxel engine for verifiable Minecraft architecture, built for AI agents and technical builders.**

Deterministic voxel compilation & programmable Rhai geometry · physical audits, auto-repair & Studio-token human-gated appeals · independent `.litematic` / `.schem` contract verification · 51-tool MCP server (`progressive` default) + Pure-TCP `:7861` · embedded Three.js WebGL2 3D Studio (optional `wgpu` compute for offline raycast, minimap, terrain, and erosion) · `GNU AGPL-3.0-or-later`

| Jiangnan Courtyard Pavilion | Gothic Spire Cathedral |
| --- | --- |
| ![Jiangnan Courtyard Pavilion](docs/images/showcase_jiangnan_cleanroom.png) | ![Gothic Cathedral](docs/images/showcase_gothic_cleanroom.png) |

[Download Release](https://github.com/ChthollySeniorious1105/ouranix/releases/latest) | [Quick Start & MCP Setup](#quick-start--mcp-setup) | [Human Quick-Start Manual (HTML)](docs/manual.html) | [Benchmarks & Verifier](BENCHMARK.md) | [Ecosystem](#ecosystem--alternatives) | [`llms.txt`](llms.txt) | [Docs & Community](#community--documentation)

> **Why Deterministic Compilation Instead of 3D Diffusion? (Postmortem: [`MCVoxelAI`](https://github.com/ChthollySeniorious1105/MCVoxelAI))**: Before writing Ouranix, we trained four generations of native 3D Minecraft voxel diffusion models on a 32 GB GPU (`GeoVAE3D` 30.7M / `97.71%` IoU, `GeoDiT3D-B` 211.8M / 15,000 steps, `VoxelPainter3D` 37.8M). Even 2–3% per-voxel noise breaks stair `facing`/`half` states, roof ridges, and walkable interiors, and clean copyright-safe 3D datasets are hard to come by. The MIT-licensed notes in [`ChthollySeniorious1105/MCVoxelAI`](https://github.com/ChthollySeniorious1105/MCVoxelAI) explain why Ouranix splits agent planning from deterministic Rust compilation and independent verification.  
> **Verifier & Benchmark Scope**: Zero-dependency `.litematic` / `.schem` cross-checker [`bench/verify.py`](bench/verify.py) + 20-task harness [`bench/eval_agents.py`](bench/eval_agents.py) (additionally **MIT-licensed** via [`bench/LICENSE`](bench/LICENSE) so any third-party tool can reuse or fork them without AGPL copyleft; see [`BENCHMARK.md`](BENCHMARK.md)). **Only builds whose SHA-256 matches the official manifest may be called the Ouranix Cross-Checker** (per-release hashes in [`bench/SHA256SUMS.txt`](bench/SHA256SUMS.txt) / [`bench/CROSS_CHECKER_SHA256.json`](bench/CROSS_CHECKER_SHA256.json) with `known-good` / `known-bad` test vectors in [`bench/vectors/`](bench/vectors/README.md); verify with `python bench/checksums.py --verify`). *This is a product-configuration comparison (recommended stack per model tier), not a bare-model benchmark; L0/L1 runs are author-executed and current L3 blind votes (`203` votes / `12` browsers) are an initial seed batch.*

---

## Quick Start & MCP Setup

```text
Extract archive → Run ouranix (double-click or ./ouranix) → Run ./ouranix connect to wire your MCP client (add --smoke to also run a verification build)
```

Download the standalone archive from [GitHub Releases (Latest)](https://github.com/ChthollySeniorious1105/ouranix/releases/latest) (no Node.js or Python required):

- **Windows x64**: Extract `Ouranix-v1.8.3-win64.zip` and double-click **`ouranix.exe`** (or run `.\ouranix.exe` in PowerShell).
- **Linux x64**: Extract `Ouranix-v1.8.3-linux-x64.tar.gz` and run **`./ouranix`**.
- **macOS Universal**: Extract `Ouranix-v1.8.3-macos-universal.zip` and double-click **`ouranix`** or run **`./ouranix`** (if Gatekeeper blocks an unsigned archive, run `xattr -dr com.apple.quarantine . && chmod +x ouranix`).

Launching `ouranix` with no subcommand starts HTTP `:7860` (`progressive` MCP) + Pure-TCP `:7861` and opens Studio in your browser automatically (pass `--no-browser` or set `OURANIX_NO_BROWSER=1` for headless use; `OURANIX_PORT` / `OURANIX_TCP_PORT` / `--port` / `--no-gpu` work directly without needing `serve`).

**Updating an existing installation:** If `ouranix --help` does not list `update` yet, install a release containing it manually once. Then stop running instances and run `./ouranix update` (Windows PowerShell: `.\ouranix.exe update`). Enter `Y` to download and verify the upstream release before replacing the executable; Enter or `N` cancels. Projects and settings are left alone.

The embedded 3D inspection workbench opens at **`http://127.0.0.1:7860/`** (live **EN / 中文** switcher on the top bar; built-in reference at `/manual`, unified error codes at `/manual#errors`; or download and open the standalone engine-independent human quick-start guide [`docs/manual.html`](docs/manual.html) directly in any browser) for real-time agent viewport monitoring, design-branch review, 3D pin annotations, and zero-MCP quick trials (click **Wizard** to generate, inspect, and export a sample build immediately before wiring an AI client). If no local Minecraft client `.jar` is present, an optional EULA dialog extracts vanilla textures locally; skipping it runs immediately on clean-room procedural textures.

> **Architecture & Benchmark Scope**: Voxel editing, chunk meshing, structural audits, and NBT export run on multi-core Rust CPU. The live 3D viewport is embedded **Three.js WebGL2**. `wgpu` handles only 4 compute pipelines (offline raycast camera, satellite minimap, macro terrain, and hydraulic erosion; `--no-gpu` keeps every feature working). The 1M / 10M timings in [`BENCHMARK.md`](BENCHMARK.md) (`examples/large_world_benchmark.json`) were measured manually on a **32-core / 128 GB RAM / RTX 5090** workstation (10M is not run in CI); standard laptops will be slower.

<details>
<summary>Build from Source & Headless CLI (doctor / diag / replay / audit / render / export)</summary>

```bash
# Requires Rust 1.89+ (Edition 2024); Cargo embeds the committed frontend assets (no Node.js needed)
cargo build --release --locked --bin ouranix
./target/release/ouranix serve --port 7860 --tcp-port 7861

# Headless CLI: environment doctor / diagnostics bundle / deterministic recipe replay / audit / render / export / safe mode
./target/release/ouranix doctor
./target/release/ouranix diag --out diag.zip
./target/release/ouranix replay examples/jiangnan_pavilion.recipe.json --audit --export ouranix
./target/release/ouranix audit build.litematic --json
./target/release/ouranix render build.litematic --out preview.png
./target/release/ouranix export build.litematic --format blueprint-html
./target/release/ouranix serve --safe-mode

# Zero-dependency independent artifact contract verifier (supports shareable --badge-svg and --html-report)
python bench/verify.py examples/canal_station_complex.litematic --task examples/tasks/canal_station.json --badge-svg /tmp/badge.svg --html-report /tmp/report.html --strict

# Isolated Verify web service (upload .litematic / .schem; independent of the main engine)
python scripts/verify_web.py --host 127.0.0.1 --port 7870

# 20-task multi-agent & human-preference (decision_choices.jsonl) evaluation harness (supports external blind --suite <dir>)
python bench/eval_agents.py --suite examples/tasks/suite_v1 --validate-only

# One-click 20-task L3 blind human-preference voting web app (port 7861, cookie + IP hash + rate limit)
python scripts/blind_eval_web.py --host 0.0.0.0 --port 7861
```

When editing the frontend, modify `web/ts/` and commit the generated `web/js/` files together:

```bash
pnpm install --frozen-lockfile
pnpm dev                          # Start Rust + Vite with live reload
pnpm typecheck                    # Type-check only without emitting JS
pnpm build:web && pnpm check:web  # Emit JS and verify outputs byte-for-byte
pnpm build                        # Build frontend and embedded Rust release binary
```

Development checks and release packaging (see [`docs/CONTRIBUTING.md`](docs/CONTRIBUTING.md)):

```bash
cargo fmt --all -- --check
OURANIX_NO_AUTO_MC_JAR=1 cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
python bench/test_verify.py -v
python bench/test_eval_agents.py -v
python scripts/check_docs_sync.py
python scripts/build_skills.py --dist release --version 1.8.3
python scripts/package_release.py --version 1.8.3
python scripts/test_packaging.py -v
```

</details>

---

## Connect Your AI Agent

Run `./ouranix connect` (Windows: `.\ouranix.exe connect`) to interactively configure global MCP settings for **Codex / Claude Code / OpenCode / Antigravity (Gemini) / Pi / Oh My Pi** and optionally install the 13 official Skills (including the ~6 KB pure-tool & vision `ouranix_minimal` for frontier models):

```bash
./ouranix connect          # Configure your MCP client (+ optional 13 official Skills)
./ouranix connect --smoke  # Optional: after connecting, run a <=60s zero-GPU / zero-JAR starter house build to verify the full pipeline
```

> **`connect` vs `connect --smoke`**: `./ouranix connect` only writes client MCP configuration (and optional Skills); adding `--smoke` additionally executes a fast local starter-house smoke build (`0` blocking defects, no GPU or client `.jar` needed) to confirm your installation works end-to-end.

Or add the Streamable HTTP MCP endpoint manually (run `./ouranix setup <client>` for client-specific snippets, or browse [`configs/`](configs/)):

```json
{
  "mcpServers": {
    "ouranix": {
      "url": "http://127.0.0.1:7860/mcp"
    }
  }
}
```

- Default `/mcp` serves **`?profile=progressive`** (15 tools: 14 core + `ouranix_discover_tools`, ~16 KB schema; all 51 native tools remain directly callable or discoverable on demand).
- For lightweight/fast models, pair default `/mcp` (`progressive`) with `skills/ouranix_weak/SKILL.md`, or use **Pure-TCP `:7861`** (`scripts/ouranix_tcp.py` / `ouranix tcp`) for scripted & eval workflows. *(Legacy `?profile=weak` is retired and returns `410 Gone`; its 14-tool schema is archived in [`bench/fixtures/weak_profile/`](bench/fixtures/weak_profile/README.md). See [`llms.txt`](llms.txt) for full agent instructions and legacy/debug options.)*

<details>
<summary>Pure-TCP Python SDK Example & Remote Auth</summary>

```python
from scripts.ouranix_tcp import OuranixTCP

with OuranixTCP("127.0.0.1", 7861, world="my_build") as c:
    pal = c.palette_harmony("#8C5A3C", harmony="analogous")["data"]
    c.pipe([
        {"op": "sculpt_terrain", "part_id": "site", "args": {"cx": 0, "cz": 0, "rx": 24, "rz": 24, "profile": "flat", "base_y": 64}},
        {"op": "build_structure", "part_id": "hall", "args": {"kind": "hall_box", "cx": 0, "y": 64, "cz": 0, "w": 15, "h": 11, "d": 13, "wall": pal["wall_ramp"][0], "trim": pal["trim"], "porch_side": "south", "jetty": True}},
        {"op": "build_structure", "part_id": "roof", "args": {"kind": "parametric_roof", "cx": 0, "y": "@hall.roof_y", "cz": 0, "w": 17, "d": 15, "h": 7, "block": pal["roof"], "profile": "concave"}},
    ])
    c.assert_craft_pass()
    c.export("my_build", "litematic", check=True)
```

Remote access requires explicitly passing `--allow-remote` with a strong `--auth-token` (see [`docs/SECURITY.md`](docs/SECURITY.md) and [`configs/ouranix.env.example`](configs/ouranix.env.example)):

```bash
ouranix serve --allow-remote --auth-token "your-strong-random-secret"
```

</details>

---

## Core Capabilities

- **Bilingual 3D Studio & Design Branches**: Single binary with an embedded Three.js WebGL2 viewport, async local `.jar` texture extraction, live **English / 中文** UI switching (Studio and offline manual), 4 local parametric wizards, crash recovery, and `ouranix_design_choice` (samples 2–4 variants with server-rendered thumbnails; compare in Studio with keys `1–4` and commit atomically).
- **Programmable Geometry & Preset Primitives**: Combine 33 parametric structure primitives (`ouranix_build_structure`) with unrestricted Rhai architectural geometry in `ouranix_eval_sculpt` (`mirror_x/z/xz`, `radial_set`, `repeat_linear`, `bezier3`, `bezier_tube`, `polygon_fill`, `revolve`, `hollow_revolve`, `loft_y`, SDF primitives `sd_*`, smooth blends `smin`/`smax`, plus `part_id` / `replace_part` / `auto_resolve`).
- **Physical Audits, Auto-Repair & Studio-Token Human Appeals**: Built-in `audit_craft` (with `physical_only=true` to check physical invariants without style-proxy advisories) and `ouranix_fix` repair floating clusters, unsupported gravity blocks, roof pinholes, and sealed rooms. Suspected false-positive blocking gates can be appealed only after multiview PNG inspection via `ouranix_inspect_region(mode="appeal_audit")`: a human must click Approve in Ouranix Studio to mint a one-time `approval_token` bound to `(decision_id, world.revision)` (agents cannot self-approve with `human_confirmed=true`), and approved waivers expire immediately if any voxel is modified. Exported schematics can also be checked independently with [`bench/verify.py`](bench/verify.py) and evaluated in the 20-task L3 blind voting web app (`scripts/blind_eval_web.py`).
- **Exports & Replay**: Minecraft Java world saves `.zip` (including in-place `.mca` patching with `session.lock` checks), `Litematica v6/v7` (`.litematic`), Sponge `.schem`, legacy `.schematic`, `.glb` (glTF 2.0), offline 3D showcase `.html`, layer-by-layer blueprint `.html`, survival shulker BOMs, and deterministic `.recipe.json` replays.

---

## Ecosystem & Alternatives

Ouranix targets AI-agent developers, server admins, map makers, and technical builders who want deterministic compilation, independent verification, and safe save write-back. For other workflows, several community tools cover different parts of the space:

| Workflow / Need | Project | License / Distribution | Focus |
| --- | --- | --- | --- |
| **Deterministic engine, cross-checker verification, atomic rollback & safe `.mca` save write-back** | **Ouranix (this repo)** | `AGPL-3.0-or-later` (`bench/` also `MIT`) | Rust voxel compiler · physical audit & auto-repair · `bench/verify.py` (`MIT`) cross-checker · multi-branch design review · `.litematic` / `.schem` / in-place `.mca` |
| Desktop 3D block editor + local MCP sharing undo history, global resource packs & Bedrock `.mcstructure` | [BuilderMCP (方块工坊)](https://github.com/IAFEnvoy/BuilderMCP) | `AGPL-3.0` (Open-source Tauri 2 + Three.js) | Full interactive 3D desktop editor + local MCP with modded block search/favorites, `.nbt` / `.litematic` / `.mcstructure` I/O, action record/replay & transparent PNG export |
| Local NL-to-`.litematic` generator from imported terrain schematics with guided previews | [menghuigit (梦绘)](https://github.com/chaijiaxiugou/menghuigit) | `GPL-3.0` (Open-source Python) | Import terrain schematics, describe single buildings or clusters in natural language, preview construction steps, and export `.litematic` |
| Build directly inside a live Minecraft world without switching to external MCP/CLI | [SmartBuilder](https://github.com/xuebogod-lab/smartbuilder) | `MIT` (Open-source NeoForge `1.21.1` mod) | Standalone in-game mod bringing AI-assisted architectural planning directly inside Minecraft |
| Dedicated 3D architectural workbench & agent workflow | [Archivox](https://github.com/ariamather/Archivox) | Closed-source workbench | 3D Minecraft building workbench and agent-assisted workflow |
| Zero-install browser-based web generation without local setup | [PixelBuilder (像素景构)](https://pixelbuilder.cn/) | Source-available web service (sustainability unknown) | Hosted web builder with no local setup required; currently has no payment/top-up entry, and long-term operational sustainability is unknown |

**Explicit Non-Goals (Out of Scope)**:
- **No in-game live Mod MCP**: Live building inside a running Minecraft client belongs to client-mod projects such as `SmartBuilder`. Ouranix stays an offline, auditable voxel compiler decoupled from MC client versions and mod loaders.
- **No native Bedrock `.mcstructure` direct export**: Bedrock worlds/structures can be converted from `.litematic` / `.schem` / `.mca` via external converters such as Chunker rather than maintaining a parallel Bedrock exporter here.
- **No adjacent MC authoring tools**: Out of scope are YSM model authoring, Minecraft mod development, shader packs, and skin editors.

*Independent community directory for reference only — no sponsorship, affiliation, endorsement, ranking, or rating. Descriptions summarize each project's public repository and docs.*

---

## Community & Documentation

- **QQ Group: `1134551346`** (troubleshooting, build showcases, release alerts) · **GitHub**: [Issues](https://github.com/ChthollySeniorious1105/ouranix/issues) · **Videos**: [`docs/VIDEOS.md`](docs/VIDEOS.md)
- **Contribute (No Rust Required)**: [`showcase/`](showcase/README.md) (build showcases) | [`repro/`](repro/README.md) (minimal `< 200 KB` bug reproducers) | [`tasks/`](tasks/README.md) (external `verify.py` benchmark tasks) | [`skills/`](skills/README.md) (architectural style skills) | [`bench/reports/`](bench/reports/README.md) (independent third-party benchmark reruns)
- **Documentation**: [`docs/manual.html`](docs/manual.html) (standalone offline Ore UI human manual, zh-CN — download & open in browser) | [`docs/MANUAL.md`](docs/MANUAL.md) (full technical manual) | [`CHANGELOG.md`](CHANGELOG.md) (release history) | [`docs/BRAND.md`](docs/BRAND.md) (brand & license lineage) | [`docs/FAQ.md`](docs/FAQ.md) (engineering FAQ, zh-CN) | [`BENCHMARK.md`](BENCHMARK.md) (objective benchmarks & independent verifier) | [`llms.txt`](llms.txt) (agent entrypoint) | [`docs/DESIGN.md`](docs/DESIGN.md) (design trade-offs) | [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) (architecture) | [`docs/SECURITY.md`](docs/SECURITY.md) (security) | [`docs/PROVENANCE.md`](docs/PROVENANCE.md) (provenance & compliance) | [`docs/CONTRIBUTING.md`](docs/CONTRIBUTING.md) (contributing) | [`TODO.md`](TODO.md) (roadmap)

<details>
<summary>Compatibility, Brand History & Known Limitations</summary>

- **Brand History (`Ouranos` → `Artismix` → `Ouranix`)**: Names evolved with the architecture while sole-author ownership and backward compatibility never changed — full timeline, AGPL transition (`v1.3.0`), and why `<= v1.2.4` tags were purged are consolidated in [`docs/BRAND.md`](docs/BRAND.md). Legacy `.ouranos` saves, `ouranos_*` MCP tool aliases, `ouranos_config.json`, `X-Ouranos-Token`, and `ovox_studio.py` remain backward-compatible.
- **Minecraft Versions & Mods**: Discrete support for Java `1.20.1`, `1.21.1`, `1.21.11` (default), and `26.3`; hot-load NeoForge / Fabric / Forge mod `.jar`s and custom resource packs `.zip`.
- **Zero Mojang Textures & Optional `ffmpeg`**: Neither the repository nor release archives bundle copyrighted vanilla textures; exporting 60fps MP4 flythrough/growth videos requires local `ffmpeg` (check via `ouranix doctor`).

</details>

---

## Sponsors & Acknowledgements

The 12 supporters below were early paid users of Ouranix. After the project transitioned to AGPL-3.0 open source, unconditional refunds were offered to all paid users; 1 user requested and received a refund, while the rest chose to keep their contributions as sponsorships. Thank you for your support.

Special thanks to all 12 supporters who sponsored **Ouranix** on [Afdian (Chtholli)](https://ifdian.net/a/Chtholli?tab=sponsor) (full list in [`CONTRIBUTORS.md`](CONTRIBUTORS.md)):

| Sponsor | Sponsor | Sponsor | Sponsor |
| --- | --- | --- | --- |
| [liuzc](https://ifdian.net/u/f677ee380aba11ef842552540025c377) | [爱发电用户\_26cbc](https://ifdian.net/u/26cbcb02eaee11f1b63b5254001e7c00) | [爱发电用户\_FfX9](https://ifdian.net/u/e3c855ba8c6911f1ae4e5254001e7c00) | [爱发电用户\_5HGc](https://ifdian.net/u/cc1ff24e8c3a11f1923b52540025c377) |
| [zhenshiz](https://ifdian.net/a/zhenshiz) | [爱发电用户\_57ebc](https://ifdian.net/u/57ebc508ebb011f19ec952540083324c) | [喀耳刻](https://ifdian.net/u/46180a84fb8611eeb05352540025c377) | [T1ME](https://ifdian.net/a/Millian) |
| [游一王](https://ifdian.net/u/62044ae0a4fe11f18be952540025c377) | [水晶](https://ifdian.net/u/5c6f893ebffe11ed981a52540025c377) | [爱发电用户\_NHVR](https://ifdian.net/u/5a9d3d545a9011ee9eff52540025c377) | [爱发电用户\_bd02e](https://github.com/Iris-Nebula) |

---

## License

- Copyright (c) 2026 Ouranix Contributors.
- Core engine (`src/`, `crates/`) and Studio (`web/`) are licensed under **[GNU Affero General Public License v3.0 or later (`AGPL-3.0-or-later`)](LICENSE)**.
- **Explicit Exemptions ([`LICENSE-EXCEPTIONS.md`](LICENSE-EXCEPTIONS.md) & [`LICENSE`](LICENSE) Section 7)**:
  - **User-Created Outputs**: All builds, saves, schematics, renders, videos, BOMs, recipes, and exported HTML/blueprint/datapack outputs generated with Ouranix are **100% exempt from AGPL copyleft** and remain 100% owned by their creators for commercial or non-commercial use.
  - **Verifier & Benchmark Suite (`MIT`)**: `bench/`, `examples/tasks/suite_v1/`, `tasks/`, `scripts/verify_web.py`, and `scripts/blind_eval_web.py` are additionally licensed under the **[MIT License](bench/LICENSE)** so any third-party project, CI pipeline, or evaluator can reuse or fork them without AGPL obligations.
- Not an official Minecraft product; not approved by or associated with Mojang AB or Microsoft.
