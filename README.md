# Ouranix

**English** | [简体中文](README.zh-CN.md)

> **Release Channels**: GitHub Pre-releases (hyphenated tags) are the testing channel. Daily stable builds are posted in **QQ Group `1134551346`**, and GitHub `Latest` tracks promoted stable releases.

**A local Rust voxel engine for verifiable Minecraft architecture, built for AI agents and technical builders.**

Deterministic voxel compilation · structural audits & auto-repair · independent `.litematic` / `.schem` contract verification · 51-tool MCP server (`progressive` / `full` / `weak`) + Pure-TCP `:7861` · embedded Three.js WebGL2 3D Studio (optional `wgpu` compute for offline raycast, minimap, terrain, and erosion) · `GNU AGPL-3.0-or-later`

| Jiangnan Courtyard Pavilion                                                 | Gothic Spire Cathedral                                         |
| --------------------------------------------------------------------------- | -------------------------------------------------------------- |
| ![Jiangnan Courtyard Pavilion](docs/images/showcase_jiangnan_cleanroom.png) | ![Gothic Cathedral](docs/images/showcase_gothic_cleanroom.png) |

[Download Release](https://github.com/ChthollySeniorious1105/ouranix/releases/latest) | [Quick Start & MCP Setup](#quick-start--mcp-setup) | [Benchmarks & Verifier](BENCHMARK.md) | [Ecosystem](#ecosystem--alternatives) | [`llms.txt`](llms.txt) | [Docs & Community](#community--documentation)

> **Why Deterministic Compilation Instead of 3D Diffusion? (Postmortem: [`MCVoxelAI`](https://github.com/ChthollySeniorious1105/MCVoxelAI))**: Before writing Ouranix, we trained four generations of native 3D Minecraft voxel diffusion models on a 32 GB GPU (`GeoVAE3D` 30.7M / `97.71%` IoU, `GeoDiT3D-B` 211.8M / 15,000 steps, `VoxelPainter3D` 37.8M). Even 2–3% per-voxel noise breaks stair `facing`/`half` states, roof ridges, and walkable interiors, and clean copyright-safe 3D datasets are hard to come by. The MIT-licensed notes in [`ChthollySeniorious1105/MCVoxelAI`](https://github.com/ChthollySeniorious1105/MCVoxelAI) explain why Ouranix splits agent planning from deterministic Rust compilation and independent verification.  
> **Verifier & Demos**: Zero-dependency `.litematic` / `.schem` checker [`bench/verify.py`](bench/verify.py) + 20-task harness [`bench/eval_agents.py`](bench/eval_agents.py) ([`BENCHMARK.md`](BENCHMARK.md)) · Bilibili: [Source Walkthrough](https://www.bilibili.com/video/BV19ckyzBEWT/) | [Renders](https://www.bilibili.com/video/BV1pnkhzEEj2/)

---

## Quick Start & MCP Setup

```text
Extract archive → Start ouranix serve → Run ./ouranix connect --smoke to wire your MCP client & verify your first auditable build
```

Download the standalone archive from [GitHub Releases (Latest)](https://github.com/ChthollySeniorious1105/ouranix/releases/latest) (no Node.js or Python required):

- **Windows x64**: Extract `Ouranix-v1.6.6-win64.zip` and run **`start_ouranix.bat`** (or **`start_ouranix_weak.bat`** for weak-model default).
- **Linux x64**: Extract `Ouranix-v1.6.6-linux-x64.tar.gz` and run **`./start_ouranix.sh`**.
- **macOS Universal**: Extract `Ouranix-v1.6.6-macos-universal.zip` and run **`start_ouranix.command`** (if Gatekeeper blocks an unsigned archive, run `xattr -dr com.apple.quarantine . && chmod +x ouranix start_ouranix*.sh start_ouranix*.command`).

**Updating an existing installation:** If `ouranix --help` does not list `update` yet, install a release containing it manually once. Then stop running instances and run `./ouranix update` (Windows PowerShell: `.\ouranix.exe update`). Enter `Y` to download and verify the upstream release before replacing the executable; Enter or `N` cancels. Projects, settings and launcher scripts are left alone.

The embedded 3D inspection workbench opens at **`http://127.0.0.1:7860/`** (live **EN / 中文** switcher on the top bar; offline reference at `/manual`, unified error codes at `/manual#errors`) for real-time agent viewport monitoring, design-branch review, 3D pin annotations, and zero-MCP quick trials (click **Wizard** to generate, inspect, and export a sample build immediately before wiring an AI client). If no local Minecraft client `.jar` is present, an optional EULA dialog extracts vanilla textures locally; skipping it runs immediately on clean-room procedural textures.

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
python scripts/build_skills.py --dist release --version 1.6.6
python scripts/package_release.py --version 1.6.6
python scripts/test_packaging.py -v
```

</details>

---

## Connect Your AI Agent

One command configures global MCP settings for **Codex / Claude Code / OpenCode / Antigravity (Gemini) / Pi / Oh My Pi**, optionally installs the 12 official Skills, and with `--smoke` verifies a zero-blocking starter house with zero GPU and zero client `.jar`:

```bash
./ouranix connect --smoke
```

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
- Load all 51 tools upfront with `?profile=full`; for lightweight or fast models, use Pure-TCP `:7861` or `?profile=weak` (14 tools with explicit `kind` enums). See [`llms.txt`](llms.txt) for full agent instructions.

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
- **Physical Audits & Auto-Repair**: Built-in `audit_craft` checks and `ouranix_fix` repair floating clusters, unsupported gravity blocks, roof pinholes, and sealed rooms. Exported schematics can also be checked independently with [`bench/verify.py`](bench/verify.py).
- **Exports & Replay**: Minecraft Java world saves `.zip` (including in-place `.mca` patching with `session.lock` checks), `Litematica v6/v7` (`.litematic`), Sponge `.schem`, legacy `.schematic`, `.glb` (glTF 2.0), offline 3D showcase `.html`, layer-by-layer blueprint `.html`, survival shulker BOMs, and deterministic `.recipe.json` replays.

---

## Ecosystem & Alternatives

Ouranix targets AI-agent developers, server admins, map makers, and technical builders who want deterministic compilation, independent verification, and safe save write-back. For other workflows, several community tools cover different parts of the space:

| Workflow / Need                                                                                          | Project                                                          | License / Distribution                         | Focus                                                                                                                                                                        |
| -------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------- | ---------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Deterministic engine, independent verification, atomic rollback & safe `.mca` save write-back**        | **Ouranix (this repo)**                                          | `AGPL-3.0-or-later` (Open-source local binary) | Rust voxel compiler · physical audit & auto-repair · `bench/verify.py` independent verifier · multi-branch design review · `.litematic` / `.schem` / in-place `.mca`         |
| Desktop 3D block editor + local MCP sharing undo history, global resource packs & Bedrock `.mcstructure` | [BuilderMCP (方块工坊)](https://github.com/IAFEnvoy/BuilderMCP)  | `AGPL-3.0` (Open-source Tauri 2 + Three.js)    | Full interactive 3D desktop editor + local MCP with modded block search/favorites, `.nbt` / `.litematic` / `.mcstructure` I/O, action record/replay & transparent PNG export |
| Local NL-to-`.litematic` generator from imported terrain schematics with guided previews                 | [menghuigit (梦绘)](https://github.com/chaijiaxiugou/menghuigit) | `GPL-3.0` (Open-source Python)                 | Import terrain schematics, describe single buildings or clusters in natural language, preview construction steps, and export `.litematic`                                    |
| Build directly inside a live Minecraft world without switching to external MCP/CLI                       | [SmartBuilder](https://github.com/xuebogod-lab/smartbuilder)     | `MIT` (Open-source NeoForge `1.21.1` mod)      | Standalone in-game mod bringing AI-assisted architectural planning directly inside Minecraft                                                                                 |
| Dedicated 3D architectural workbench & agent workflow                                                    | [Archivox](https://github.com/ariamather/Archivox)               | Closed-source workbench                        | 3D Minecraft building workbench and agent-assisted workflow                                                                                                                  |

_Independent community directory with no sponsorship, affiliation, or ranking. Descriptions come from each project's public repo and docs._

---

## Community & Documentation

- **QQ Group: `1134551346`** (troubleshooting, build showcases, release alerts) · **GitHub**: [Issues](https://github.com/ChthollySeniorious1105/ouranix/issues) · **Videos**: [`docs/VIDEOS.md`](docs/VIDEOS.md) ([Live Walkthrough](https://www.bilibili.com/video/BV19ckyzBEWT/) | [Render Showcase](https://www.bilibili.com/video/BV1pnkhzEEj2/))
- **Contribute (No Rust Required)**: [`showcase/`](showcase/README.md) (build showcases) | [`repro/`](repro/README.md) (minimal `< 200 KB` bug reproducers) | [`tasks/`](tasks/README.md) (external `verify.py` benchmark tasks) | [`skills/`](skills/README.md) (architectural style skills) | [`bench/reports/`](bench/reports/README.md) (independent third-party benchmark reruns)
- **Documentation**: [`docs/FAQ.md`](docs/FAQ.md) (engineering FAQ, zh-CN) | [`BENCHMARK.md`](BENCHMARK.md) (objective benchmarks & independent verifier) | [`docs/MANUAL.md`](docs/MANUAL.md) (full manual) | [`llms.txt`](llms.txt) (agent entrypoint) | [`docs/DESIGN.md`](docs/DESIGN.md) (design trade-offs) | [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) (architecture) | [`docs/SECURITY.md`](docs/SECURITY.md) (security) | [`docs/PROVENANCE.md`](docs/PROVENANCE.md) (provenance & compliance) | [`docs/CONTRIBUTING.md`](docs/CONTRIBUTING.md) (contributing) | [`TODO.md`](TODO.md) (roadmap)

<details>
<summary>Compatibility, Brand History & Known Limitations</summary>

- **Brand History (Ouranos → Artismix → Ouranix)**: Legacy `.ouranos` saves, `ouranos_*` MCP tool aliases, `ouranos_config.json`, `X-Ouranos-Token`, and `ovox_studio.py` remain backward-compatible.
- **Minecraft Versions & Mods**: Discrete support for Java `1.20.1`, `1.21.1`, `1.21.11` (default), and `26.3`; hot-load NeoForge / Fabric / Forge mod `.jar`s and custom resource packs `.zip`.
- **Zero Mojang Textures & Optional `ffmpeg`**: Neither the repository nor release archives bundle copyrighted vanilla textures; exporting 60fps MP4 flythrough/growth videos requires local `ffmpeg` (check via `ouranix doctor`).

</details>

---

## Sponsors & Acknowledgements

Special thanks to all 12 supporters who sponsored **Ouranix** on [Afdian (Chtholli)](https://ifdian.net/a/Chtholli?tab=sponsor) (full list in [`CONTRIBUTORS.md`](CONTRIBUTORS.md)):

| Sponsor                                                         | Sponsor                                                                    | Sponsor                                                                   | Sponsor                                                                    |
| --------------------------------------------------------------- | -------------------------------------------------------------------------- | ------------------------------------------------------------------------- | -------------------------------------------------------------------------- |
| [liuzc](https://ifdian.net/u/f677ee380aba11ef842552540025c377)  | [爱发电用户\_26cbc](https://ifdian.net/u/26cbcb02eaee11f1b63b5254001e7c00) | [爱发电用户\_FfX9](https://ifdian.net/u/e3c855ba8c6911f1ae4e5254001e7c00) | [爱发电用户\_5HGc](https://ifdian.net/u/cc1ff24e8c3a11f1923b52540025c377)  |
| [zhenshiz](https://ifdian.net/a/zhenshiz)                       | [爱发电用户\_57ebc](https://ifdian.net/u/57ebc508ebb011f19ec952540083324c) | [喀耳刻](https://ifdian.net/u/46180a84fb8611eeb05352540025c377)           | [T1ME](https://ifdian.net/a/Millian)                                       |
| [游一王](https://ifdian.net/u/62044ae0a4fe11f18be952540025c377) | [水晶](https://ifdian.net/u/5c6f893ebffe11ed981a52540025c377)              | [爱发电用户\_NHVR](https://ifdian.net/u/5a9d3d545a9011ee9eff52540025c377) | [爱发电用户\_bd02e](https://ifdian.net/u/bd02e79a66d911efbc3d52540025c377) |

---

## License

- Copyright (c) 2026 Ouranix Contributors.
- Source code is licensed under **[GNU Affero General Public License v3.0 or later (`AGPL-3.0-or-later`)](LICENSE)** with **Section 7 Additional Permissions** (at the end of [`LICENSE`](LICENSE)) exempting all user-created builds, saves, schematics, renders, and exported HTML/blueprint/datapack outputs from AGPL copyleft. Creators keep 100% ownership for commercial or non-commercial use. Not an official Minecraft product; not approved by or associated with Mojang AB or Microsoft.
