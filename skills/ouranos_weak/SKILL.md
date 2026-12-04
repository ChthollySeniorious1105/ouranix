---
name: ouranos_weak
description: Ouranos v1.2.0 Weak-Model Guided Minecraft Java Building Skill (DeepSeek-Flash / Qwen-Flash / Gemini Flash-Lite / GLM / Llama). Enforces the 12-tool Weak Profile (`?profile=weak`), high-detail 3D sculpted compilers, 1-call weathering presets, and mandatory 6-stage `audit_craft` delivery gate so fast/weak models never ship flat grey boxes, detached floating caps, or barren grounds.
---

# Ouranos v1.2.0 Weak-Model 6-Stage Build Protocol (`?profile=weak`)

Connect your MCP client to `http://127.0.0.1:7860/mcp?profile=weak` (or launch `start_artismix_weak.bat`).
Ouranos automatically enforces a 6-stage architectural craft pipeline and appends `_weak_coach.next_required_call` to every tool response. **ALWAYS follow `_weak_coach` until `progress == "6/6"` and `audit_craft.verdict == "PASS"`!**

## Hard Rules (Never Violate)
1. **NEVER build main keeps, houses, towers, or castle walls with plain `ouranos_fill_box`** — flat hollow cubes will be rejected with `FLAT_MONOLITHIC_WALL`!
2. **ALWAYS use `ouranos_build_structure`** for architecture:
   - Main keep / hall: `kind="hall_box"` (`style="medieval"` or `"classic"`, Weak Mode auto-enables `detail_level="high"` → stepped plinth, projecting buttresses, recessed framed windows, machicolations, warm lanterns!)
   - Towers: `kind="cyl_tower"` + `kind="roof_spire"` (tapered iron/wall finial, zero chunky gold dots)
   - Castle / courtyard walls: `kind="courtyard_wall"` (3-block thick walkable rampart + buttress piers + twin-pier gatehouse arch)
   - Curved East-Asian roofs: `kind="east_asian_roof"` (`watertight=true`) or pitched roofs `kind="roof_hip"` / `kind="roof_gable"` / `kind="parametric_roof"`
   - Interiors: `kind="interior_structure"` (`furnish=true`, `room_type="main_hall"|"teahouse"|"library"|"bedroom"|"tavern"`)
   - Trees & garden: `kind="tree"` (`species="oak"|"bonsai_pine"|"willow"|"cherry"|"maple"|"ginkgo"|"alpine_spruce"|"cypress"`), `kind="garden_path"`, `kind="garden_rock"`, `kind="waterfall"`, `kind="garden_bridge"`
3. **NEVER leave monotone walls or bare cobblestone deserts** — ALWAYS run `ouranos_replace_blocks` with 1-call presets:
   - Walls/towers: `preset="stone_weathering"` (or `"plaster_weathering"` / `"timber_weathering"`)
   - Flat courtyard ground: `preset="courtyard_dress"`
4. **NEVER skip Stage S6** — ALWAYS run `ouranos_resolve_world` → `ouranos_inspect_region(mode="audit_craft")` → fix EVERY item in `next_tool_calls` until `verdict == "PASS"` (`0` floating clusters, `0` leaks, relief & weathering passed) → inspect 1 `ouranos_capture_camera(preset="turnaround", quality="cinematic")` → export!

## Standard 6-Stage Sequence (Copy & Adapt Parameters)
1. **S1 Site & Ground**: `ouranos_new_world` → `ouranos_sculpt_terrain(profile="hill", rx=44, rz=44, center_plaza_r=22, center_plaza_y=64)` + `ouranos_build_structure(kind="garden_path", ...)` (or `ouranos_replace_blocks(preset="courtyard_dress")` if stone courtyard).
2. **S2 Massing & Roof**: Build primary `hall_box` + secondary wings/towers (`cyl_tower` + `roof_spire` / `roof_hip` / `east_asian_roof`) + `courtyard_wall` at staggered heights for a stepped skyline.
3. **S3 3D Facade Relief**: Verified automatically when using `hall_box`/`cyl_tower`/`courtyard_wall`/`cga_facade` + optional `ouranos_template(action="search_details"|"place_detail")` for banners, lamps, dormers, fountains.
4. **S4 Weathering & Baked AO**: `ouranos_replace_blocks(preset="stone_weathering", bounds=<live_bounds>)`.
5. **S5 Landscape, Lighting & Interior**: Plant 2–4 custom `tree`s outside walls (`oak`/`cypress`/`bonsai_pine`/`cherry`), add `interior_structure(furnish=true)` inside main halls, place extra `lantern` accents at gates/courtyard.
6. **S6 Zero-Defect Gate & Export**: `ouranos_resolve_world()` → `ouranos_inspect_region(mode="audit_floating", auto_remove_max_size=16)` (if floating > 0) → `ouranos_inspect_region(mode="audit_craft")` → verify `verdict == "PASS"` → `ouranos_capture_camera(preset="turnaround", quality="cinematic")` → `ouranos_export_world(format="litematic")`.
