---
name: ouranix_weak
description: Ouranix Weak-Model Guided Skill (Pure-TCP Code-First `127.0.0.1:7861` + default HTTP `/mcp` progressive profile). Separates non-negotiable physical gates (`assert_craft_pass` + `export(check=True)`) from optional anti-matchbox defaults for weak models (CIELAB `palette_harmony`, multi-tier massing, overhangs, `sculpt_stream`, `soften_edges`), and routes capable models to programmable geometry (`ouranix_eval_sculpt` / Python loops + `physical_only=true`).
---

# Ouranix Weak-Model Protocol (Pure-TCP First · Physical Gates vs Optional Guardrails)

> **Hard Priority Rule (User Requirements Always Win)**: Whenever ANY default rule, style suggestion, layout guideline, palette heuristic, or workflow step in this skill conflicts with the **user's explicit request**, **ALWAYS follow the user's request** (except system security boundaries). Never override or ignore explicit user instructions to satisfy a skill default.

> **Proxy Warning (Do Not Game Metrics)**: Only **physical/constructability gates** (`0 floating`, `0 unsupported gravity`, `0 roof holes`, `walkable interior`, `0 terrain occlusion`) are hard requirements (`blocking: true`). Geometric/palette numbers below (`silhouette_tiers`, `footprint_boxiness`, `overhang_and_void_pct`, `subblock_sculpt_pct`, `palette_harmony`) are **optional anti-matchbox defaults (`blocking: false`)** for weaker models — NEVER bolt artificial wings, fake eaves, or noisy blocks onto a clean classical, brutalist, machiya, or single-volume design just to satisfy a numeric heuristic. Capable models should write custom geometry directly via Python loops or `ouranix_eval_sculpt` (`mirror_x/z/xz`, `radial_set`, `bezier3`, `bezier_tube`, `polygon_fill`, `hollow_revolve`, `loft_y`, `sd_*`, `smin`) and pass `physical_only=true` to `audit_craft` when they want physical checks without style-proxy advisories.

## 0. Transport Choice (Always Prefer Pure-TCP Code-First when you have Python/Shell!)
1. **Pure-TCP Mode (RECOMMENDED)**: connect directly to `127.0.0.1:7861` via the bundled stdlib-only `ouranix_tcp.py` (`OuranixTCP`) or `ouranix tcp`. Every write streams live to Ouranix Studio (`http://127.0.0.1:7860/`) with zero MCP overhead.
2. **HTTP MCP Fallback** (for non-shell clients): default `http://127.0.0.1:7860/mcp` (`progressive` profile, 15 tools: 14 core + `ouranix_discover_tools`) started via `start_ouranix.bat` / `start_ouranix.command` / `./start_ouranix.sh` (note: legacy `?profile=weak` is retired and returns `410 Gone`).

---

## 1. Optional Anti-Matchbox Defaults for Weak Models (Override Freely by Typology)
**Research real references first**: whenever web search or browsing is available, search online for real-world architectural proportions, roof silhouettes, structural details, plans, and material palettes for the requested culture, era, or landmark before placing blocks. Over HTTP MCP, use `ouranix_discover_tools(tool, kind)` to inspect exact sub-schemas (<=2KB) and pass `part_id` on every architectural write.

When a prompt is underspecified and a weaker model risks emitting a bare rectangular oak box, these 5 optional defaults help raise the floor (skip any item that does not fit the requested architectural style):

1. **Palette Tool (`c.palette_harmony` / `ouranix_replace_blocks(solve_palette_only=true)` / `c.blocks`)**:
   - Optionally call `pal = c.palette_harmony(anchor=..., harmony=..., contrast="balanced")["data"]` (or over HTTP MCP `ouranix_replace_blocks(solve_palette_only=true, ...)`) to derive compatible block ramps from the live atlas, or pick your own real block IDs directly if the style is monochrome/specific.
   - **Hard contract — never guess invalid block IDs** (e.g. `"copper"` is invalid; verify exact IDs via `c.blocks(query=...)`).
2. **Massing & Silhouette (Optional Default)**:
   - For picturesque, village, or complex prompts, avoid a single featureless rectangle; composing interlocking wings or varied heights often reads better (advisory hint in `audit_craft`, `blocking: false`). If the architecture is naturally a clean single mass (temple, tower, machiya, minimalist box), keep it faithful instead of chasing `footprint_boxiness`.
3. **Custom Geometry Beyond Preset Primitives (`ouranix_eval_sculpt` / Python loops / `c.catalog`)**:
   - Inspect `c.catalog("structure")` and `c.catalog("roof")` for fast building blocks, OR write custom curved/symmetric/SDF geometry directly via `ouranix_eval_sculpt` (`mirror_x/z/xz`, `radial_set`, `bezier3`, `bezier_tube`, `polygon_fill`, `hollow_revolve`, `loft_y`, `sd_box/sphere/torus/capsule`, `smin`) or Python `set_blocks`.
   - When placing candles, flower pots, or lanterns on slabs, ALWAYS use `[type=top]` slabs (never default `[type=bottom]`) so props do not hover `0.5` blocks in midair!
4. **Overhangs, Recessed Entries & Sub-Block Trim (Optional Default)**:
   - Where appropriate for the style, recessed entries (`porch_side`, `jetty=True`, `balcony_side`, `c.colonnade`, `c.vault`) and roof eaves (`overhang >= 2`) add natural shadow depth (`overhang_and_void_pct` and `subblock_sculpt_pct` are `blocking: false` advisories, not hard gates).
5. **Ground Integration & Site Context (Optional Default)**:
   - Place architecture cleanly on top of terrain (`y0 = site["part"]["top_y"]`) so terrain never buries or occludes entrances (`TERRAIN_OCCLUDING_BUILD` IS a hard physical defect). Add climate-fitting trees/rocks/paths or `c.soften_edges(...)` / `baked_ao` weathering where it matches the setting.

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
- **Never fake success (Physical Gates Only)**: ALWAYS use `c.assert_craft_pass()` and `c.export(..., check=True)`. If `assert_craft_pass()` raises `OuranixTCPError`, fix the reported **blocking physical defects** (`TERRAIN_OCCLUDING_BUILD`, `FLOATING_BLOCKS`, `UNSUPPORTED_GRAVITY_BLOCKS`, `ENCLOSURE_LEAKS`, `UNREACHABLE_SEALED_INTERIOR`, `NO_NAMED_PARTS`) and re-run until `PASS`. Non-blocking style advisories (`RIGID_RECTANGULAR_FOOTPRINT`, `LACKS_BREATHABLE_GREY_SPACE`, `STIFF_FULLCUBE_GEOMETRY`, `NO_BOTANICAL_LANDSCAPE`, etc.) are optional hints and can be suppressed with `physical_only=true`.
- **Human-Gated False-Positive Appeal (Studio One-Time Token Required)**: Only if you believe a blocking physical gate is a genuine false positive (e.g. intentional fantasy floating island/arch or glass atrium), FIRST inspect `>= 2` multi-angle renders (or a `multiscale`/`turnaround` sheet) yourself, then call `ouranix_inspect_region(mode="appeal_audit", action="request", evidence_views=[...], rationale="...")`. A human reviewer must inspect the multiview thumbnails in Ouranix Studio and click Approve, which mints a one-time `approval_token` bound to `(decision_id, world_revision)`; redeem it via `action="resolve"` with that `approval_token` (requests without a valid Studio-minted token are strictly rejected — models cannot self-approve). Approved waivers are pinned to exact `world.revision` and expire immediately if any block is edited.
- **Reference-photo builds over Pure-TCP**: call `c.analyze_ref("<path>", ref_view="all", images="paths")` (writes crops/edges PNGs to disk + `projects/<world_id>/refspec.json` and returns clean paths + JSON with zero base64 truncation). Calibrate `bays`/`datum`/`pitch` via `c.set_refspec(...)` if needed, run `capture_camera(compare_image=..., images="paths")` before final `assert_craft_pass()`, and only use `c.visual_hull(...)` when you have calibrated orthographic `front`/`side`/`back`/`top` views (unknown or 3/4 poses auto-degrade to `structure_only`).
- **Report only real tool-returned paths**: print and report the exact `preview["path"]` and `export` paths returned by the engine — never invent file paths.
