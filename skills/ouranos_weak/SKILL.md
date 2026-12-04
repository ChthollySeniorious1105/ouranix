---
name: ouranos_weak
description: Ouranos v1.2.2 Universal Weak-Model Guided Skill (Pure-TCP Code-First `127.0.0.1:7861` + HTTP `?profile=weak` fallback). Zero hardcoded architectural samples or palettes — lets fast/lightweight models write clean parametric Python over a raw TCP socket with exact spatial part anchors, step-by-step low-res visual previews (`see=True` / `parts_color`), pairwise contact/clash scanning, deterministic `auto_repair`, and compact `receipt.v2` verdicts so the model thinks independently and delivers zero-defect builds in ANY style.
---

# Ouranos v1.2.2 Weak-Model Guided Protocol (Pure-TCP First · Zero Hardcoded Samples)

## Transport Choice (Prefer Pure TCP when you have Shell/Python!)
1. **Pure-TCP Code-First Mode (RECOMMENDED — zero MCP schema overhead, real-time 3D sync with Artismix `http://127.0.0.1:7860/`)**:
   - Connect directly to `127.0.0.1:7861` (NDJSON over raw TCP) using the bundled zero-dependency Python SDK `ouranos_tcp.py` (stdlib `socket` + `json` only) OR the CLI `ouranos tcp '{"op":"status"}'`.
   - Write **one clean parametric Python script per phase** using variables, symmetry math, loops, and returned spatial anchors (`part["roof_y"]`, `part["east_x"]`, `part["north_z"]`) instead of guessing coordinates across isolated tool calls.
2. **HTTP MCP Fallback (for non-shell clients without Python/terminal access)**:
   - Connect MCP to `http://127.0.0.1:7860/mcp?profile=weak` (or launch `start_artismix_weak.bat` / `start_artismix_weak.command`). All 6-stage craft checks & export gates apply identically.

## Core Principle: Design Everything Yourself
- **Invent your own cohesive concept before placing blocks**: define a `SPEC` dict in Python (or a short plan) with YOUR chosen culture/era, spatial hierarchy (primary volume + wings/pavilions/courtyards), roof silhouette, wall/trim/pillar/roof block palette, and matching climate flora.
- **Verify real Minecraft block IDs dynamically**: call `c.blocks(query=..., color=...)` (or `ouranos_list_mod_blocks`) whenever unsure — never guess fake IDs or reuse cliché palettes.
- **Lazy 49-Tool Discovery**: call `c.catalog()` to list all 13 tool families, or `c.catalog("structure")` / `c.catalog("sculpt")` / `c.catalog("palette")` to inspect exact parameters on demand. Any typo returns `did_you_mean`.
- **Keep perimeter walls clean**: set `crenellated=true` ONLY for fortified castles/fortresses; leave `crenellated=false` (default) for civilian, garden, palace, or modern walls.

## Pure-TCP Code-First Workflow (6 Stages + Continuous Visual Proof)
```python
from ouranos_tcp import OuranosTCP

with OuranosTCP("127.0.0.1", 7861, world="my_project") as c:
    c.new_world("my_project")
    # Define YOUR OWN dimensions & palette variables here (zero copy-paste!)
    # S1: Ground / site -> read returned anchor: site["part"]["top_y"]
    site = c.terrain(part_id="site", see=True, ...)
    base_y = site["part"]["top_y"]
    # S2 & S3: Build multi-height volumes + roofs using EXACT anchors (`part["roof_y"]`)
    # Or chain dependent ops in one roundtrip via `c.pipe([...])` using "@hall.roof_y"
    hall = c.build("hall_box", part_id="hall", y=base_y, see=True, ...)
    roof = c.build(..., part_id="roof", y=hall["part"]["roof_y"], see=True)
    # Diagnostic part separation view (non-destructive, per-part color highlight)
    c.see(mode="parts_color")
    c.measure_parts()  # arithmetically checks contact / clash / isolated parts
    # S4: Weathering / tonal shading (3-5 harmonious blocks YOU choose, only_exposed=True, exclude_gravity=True)
    c.replace(gradient_mode="baked_ao", only_exposed=True, exclude_gravity=True, ...)
    # S5: Climate-matching custom botanical trees, paths, water, interior furnishing, >= 4 light sources
    # S6: Deterministic cleanup + craft gate + visual verify + export
    c.auto_repair(dry_run=False, max_float_size=4, see=True)
    c.audit("audit_craft")
    c.see(mode="vanilla", preset="hero_3q")
    c.export("my_project_out", fmt="litematic")
```

## Non-Negotiable Quality & Reading Discipline (`receipt.v2`)
1. **Respect the 3-state `verdict` (`pass` | `fail` | `degraded`)**: NEVER treat `ok: true` or `verdict: "degraded"` as finished; read `top_defects` and `next_actions` and fix them.
2. **Use `part_id` on every major element + `c.measure_parts()`**: anchor roofs, wings, stairs, and roofs mathematically to returned `bounds` / `roof_y` / `north_z` / `south_z` / `west_x` / `east_x` so nothing floats or pokes through roofs.
3. **Inspect previews honestly**: pass `see=True` after major phases (returns 560×315 PNG path with frame-hash dedup) and inspect `mode="parts_color"` if components might collide. Use `c.mark("shell")` before risky edits and `c.revert("shell")` if a visual check fails.
4. **Complete all 6 Craft Stages before export**:
   - **S1 Site & Ground** (sculpted terrain/plinths/paths, no flat monotone slab desert)
   - **S2 Massing & Roof** (multi-height silhouette + clean roof alignment)
   - **S3 3D Facade Relief** (pilasters, recessed windows, eaves, belt courses, or `template` details)
   - **S4 Material Weathering & Shading** (`replace_blocks` with 3–5 self-chosen tonal blocks, `baked_ao` / `macro_tripartite`, `only_exposed=true`, `exclude_gravity=true`)
   - **S5 Landscape, Lighting & Interior** (custom botanical flora, furnished interior, `>= 4` lights)
   - **S6 Zero-Defect Verification** (`auto_repair` → `audit_craft` `verdict == "PASS"` → `vanilla` color check & `cinematic` showcase → export)
