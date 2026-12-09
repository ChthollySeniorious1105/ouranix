---
name: ouranix_weak
description: Ouranix v1.6.0 Alive-Silhouette Weak-Model Guided Skill (Pure-TCP Code-First `127.0.0.1:7861` + HTTP `?profile=weak` fallback). Zero hardcoded architectural samples or palettes — combines web reference research, Pure-TCP parametric Python, CIELAB `palette_harmony`, sweeping curved roofs/vaults, breathable porches/jetties/balconies, sinuous `sculpt_stream`, organic `soften_edges`, terrain-occlusion checks, and fail-loud `assert_craft_pass` + `export(check=True)` so fast/weak models create sculpted, grounded, zero-defect builds in ANY style.
---

# Ouranix v1.6.0 Alive-Silhouette Protocol (Pure-TCP First · Zero Hardcoded Samples)

> **Hard Priority Rule (User Requirements Always Win)**: Whenever ANY default rule, style suggestion, layout guideline, palette heuristic, or workflow step in this skill conflicts with the **user's explicit request**, **ALWAYS follow the user's request** (except system security boundaries). Never override or ignore explicit user instructions to satisfy a skill default.

## 0. Transport Choice (Always Prefer Pure-TCP Code-First when you have Python/Shell!)
1. **Pure-TCP Mode (RECOMMENDED)**: connect directly to `127.0.0.1:7861` via the bundled stdlib-only `ouranix_tcp.py` (`OuranixTCP`) or `ouranix tcp`. Every write streams live to Ouranix Studio (`http://127.0.0.1:7860/`) with zero MCP overhead.
2. **HTTP MCP Fallback** (for non-shell clients): `http://127.0.0.1:7860/mcp?profile=weak` (`start_ouranix_weak.bat` on Windows / `start_ouranix_weak.command` on macOS / `./start_ouranix_weak.sh` on macOS and Linux).

---

## 1. The 5 Universal Laws of Alive Architecture (Zero Preset Styles!)
**Research real references first**: whenever web search or browsing is available, actively search online for real-world architectural proportions, roof silhouettes, structural details, plans, and material palettes for the requested culture, era, or landmark before laying down blocks. Over HTTP MCP, use `ouranix_discover_tools(tool, kind)` to inspect exact sub-schemas (<=2KB) and pass `part_id` on every architectural write.

**NEVER stop at a single rectangular box with a flat triangle roof!** Master builds look *alive* because of 5 measurable geometric & perceptual laws (valid across EVERY culture, era, and genre — you invent the theme, palette anchor, and spatial layout yourself):

1. **Law 1 · Color Science First (`c.palette_harmony` / `ouranix_replace_blocks(solve_palette_only=true)` / `c.blocks`)**:
   - Pick **YOUR OWN** thematic anchor color (Hex or real MC block) + harmony mode (`analogous` | `complementary_muted` | `split_complementary` | `earth_tonal`) + `roof_tone` (`darker` | `lighter` | `accent_hue`).
   - Over Pure-TCP call `pal = c.palette_harmony(anchor=..., harmony=..., contrast="balanced")["data"]` (or over HTTP `?profile=weak` MCP call `ouranix_replace_blocks(solve_palette_only=true, anchor=..., harmony='analogous')`) so CIELAB computes non-clashing `foundation`, `wall`, `wall_ramp`, `trim`, `roof`, `roof_ramp`, `accent`, and `road_ramp` from the live atlas!
   - **Never guess shorthand block IDs** (e.g. `"copper"` is invalid; use `pal[...]` or verify exact IDs via `c.blocks(query=...)`).
2. **Law 2 · Asymmetric Multi-Tier Massing (Never One Rectangle!)**:
   - Compose **at least 3 interlocking or clustered masses at >= 3 distinct height tiers** suited to your chosen theme.
   - Target `audit_craft` metrics: **`silhouette_tiers >= 3`** and **`footprint_boxiness <= 78%`**.
3. **Law 3 · Sweeping Curves, Oblique Rotation & Cluster Entropy**:
   - Use `c.catalog("structure")` and `c.catalog("roof")` to inspect all available pure-geometry primitives (`hall`, `tower`, `colonnade`, `facade`, `roof_curved`, `roof_multi_wing`, `roof_east_asian`, `vault`, `rotated`, `curve`).
   - Break 100% axis-alignment with at least one curved or angled feature. For **multi-building clusters (`>= 3` buildings)**, rotate secondary/accent buildings by varied oblique yaw angles (`±15°/22.5°/30°/45°` via `ouranix_build_rotated` / `macro_massing(yaw=...)`) and stagger setbacks/heights so you pass `RIGID_CLUSTER_GRID` with healthy spatial entropy.
   - **Never leave `>= 6×6` dead-flat unadorned exterior walls (`FLAT_BLANK_WALL_PANEL`)**, and ALWAYS use `[type=top]` slabs (never default `[type=bottom]`) when placing candles, flower pots, or lanterns on top!
4. **Law 4 · Breathable Grey-Space**:
   - Carve deep shadow pockets so buildings breathe: use `porch_side`, `jetty=True`, `balcony_side`, `c.colonnade(...)`, `c.vault(...)`, and generous roof overhangs (`overhang >= 2`).
   - Target `audit_craft` metrics: **`overhang_and_void_pct >= 6%`** and **`subblock_sculpt_pct >= 10%`**.
5. **Law 5 · Open Grounding, Living Landscape & Edge-Softening**:
   - Sculpt natural ground (`c.terrain(profile="hill", ..., peak_height=8)` or `profile="flat"`), place your architecture cleanly on the plateau (`y0 = site["part"]["top_y"]`) so surrounding terrain never buries/occludes your build, add climate-fitting `c.tree(...)` / `c.rock(...)` / `c.stream(...)` / `c.path(...)`, and finish with `c.soften_edges(...)` + `c.replace(..., gradient_mode="baked_ao", only_exposed=True, exclude_gravity=True)`.

---

## 2. Abstract Pure-TCP Control-Flow Pattern (Fill With YOUR Own Design)
```python
from ouranix_tcp import OuranixTCP

with OuranixTCP("127.0.0.1", 7861, world="<WORLD_ID>") as c:
    c.new_world("<WORLD_ID>")
    pal = c.palette_harmony(anchor="<YOUR_HEX_OR_BLOCK>", harmony="<HARMONY>")["data"]
    site = c.terrain(part_id="site", profile="hill", cx=0, cz=0, rx=48, rz=48, base_y=64, peak_height=8, center_plaza_r=24, center_plaza_y=64)
    y0 = site["part"]["top_y"]  # build ON TOP of the plateau, never buried in a crater!

    # ... Build YOUR OWN multi-tier volumes, roofs/vaults (`y=part["part"]["roof_y"]`),
    #     landscape (trees, rocks, optional stream/bridge), weathering, and soften_edges ...

    c.measure_parts()
    c.auto_repair(dry_run=False, max_float_size=8)
    rep = c.assert_craft_pass()  # FAIL-LOUD: raises OuranixTCPError if verdict != "PASS"!
    print("PASS:", rep["verdict"], rep.get("defect_budget", {}).get("summary_ascii", ""))
    print("\n".join(rep["silhouette_ascii"]["front_skyline"]))

    pv_v = c.see(mode="vanilla", preset="front_right", width=960, height=540, force=True)
    pv_c = c.see(mode="cinematic", preset="front_right", width=960, height=540, force=True)
    pv_p = c.see(mode="parts_color", preset="front_right", width=640, height=360, force=True)
    print("PREVIEWS:", pv_v["preview"]["path"], pv_c["preview"]["path"], pv_p["preview"]["path"])

    c.call("save_world", {})
    exp_w = c.export("<WORLD_ID>", fmt="world", check=True)
    exp_l = c.export("<WORLD_ID>", fmt="litematic", check=True)
    print("EXPORTED:", exp_w["data"], exp_l["data"])
```

## 3. Non-Negotiable `receipt.v2`, Default Collaborative Choice & Honest Reporting Discipline
- **Default-ON human design choice (unless user asks for fully autonomous one-shot)**: At key silhouette/palette trade-offs (e.g., roofline profile or facade palette), call `c.design_choice("draft", spec=..., axes=["roof_profile"])` -> `c.design_choice("ask", prompt=...)` -> `c.design_choice("await", decision_id=...)` (or if `fallback=True`, ask the user in chat and commit via `c.design_choice("answer", ...)`). Number of rounds is decided by the user in conversation.
- **Never fake success**: ALWAYS use `c.assert_craft_pass()` and `c.export(..., check=True)`. If `assert_craft_pass()` raises `OuranixTCPError`, fix the reported defects (`TERRAIN_OCCLUDING_BUILD`, `FLOATING_BLOCKS`, `ENCLOSURE_LEAKS`, `FLAT_MONOLITHIC_WALL`, `FLAT_MONOLITHIC_SKYLINE`, `RIGID_RECTANGULAR_FOOTPRINT`, `LACKS_BREATHABLE_GREY_SPACE`, `STIFF_FULLCUBE_GEOMETRY`, `PALETTE_CHROMA_CLASH`, `MONOTONE_WALL_NO_WEATHERING`, `INSUFFICIENT_LIGHTING`, `NO_BOTANICAL_LANDSCAPE`) and re-run until `PASS`.
- **Reference-photo builds over Pure-TCP**: call `c.analyze_ref("<path>", ref_view="all", images="paths")` (writes crops/edges PNGs to disk + `projects/<world_id>/refspec.json` and returns clean paths + JSON with zero base64 truncation). Calibrate `bays`/`datum`/`pitch` via `c.set_refspec(...)` if needed, run `capture_camera(compare_image=..., images="paths")` before final `assert_craft_pass()`, and only use `c.visual_hull(...)` when you have calibrated orthographic `front`/`side`/`back`/`top` views (unknown or 3/4 poses auto-degrade to `structure_only`).
- **Report only real tool-returned paths**: print and report the exact `preview["path"]` and `export` paths returned by the engine — never invent file paths.
