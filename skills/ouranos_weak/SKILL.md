---
name: ouranos_weak
description: Ouranos v1.2.1 Universal Weak-Model Guided Skill (`?profile=weak`). Zero hardcoded architectural samples or block palettes — equips fast/lightweight models with a clean 13-tool surface, an objective 6-stage craft checklist, and numerical `audit_craft` self-verification so the model thinks independently and delivers refined, zero-defect builds in ANY style.
---

# Ouranos v1.2.1 Weak-Model Guided Protocol (`?profile=weak`)

Connect your MCP client to `http://127.0.0.1:7860/mcp?profile=weak` (or launch `start_artismix_weak.bat` / `start_artismix_weak.command`).

## Core Principle: Design Everything Yourself
- **Invent your own cohesive concept** before placing blocks: choose the architectural culture/era, spatial layout (primary structure + secondary wings/pavilions/courtyards), roof geometry, wall/trim/pillar/roof color palette (use `ouranos_list_mod_blocks` if unsure of real MC block IDs), and matching climate/biome flora.
- **Never copy generic plain cubes**: use `ouranos_build_structure` for main structures, roofs, towers, walls, interiors, and botanical landscapes (Weak Mode automatically enables `detail_level="high"`, `furnish=true`, and `watertight=true` while deriving every stair/slab/coping block strictly from YOUR chosen materials!).
- **Set `crenellated=true` ONLY when building fortified castles/walls**; leave `crenellated=false` (default) for civilian/garden/palace/modern perimeter walls so you get clean overhanging coping roofs derived from your chosen `cap` material.

## Mandatory 6-Stage Craft Flow (Follow `_weak_coach` to `6/6`)
1. **S1 Site & Ground**: Ground the build naturally with `ouranos_sculpt_terrain`, plinths, or paths (`garden_path`) — never leave a flat monotone slab desert.
2. **S2 Massing & Roof**: Compose staggered multi-height volumes and roofs that match your theme and align cleanly at `y` (never overlap roofs with random pillars).
3. **S3 3D Facade Relief**: Ensure real depth (pilasters, recessed framed windows, eaves, belt courses, or `ouranos_template` micro-details).
4. **S4 Material Weathering & Shading**: Call `ouranos_replace_blocks` on major surfaces using **3–5 harmonious tonal/weathered blocks you choose yourself** (`to_palette` or CIELAB `gradient_stops`) with `gradient_mode="baked_ao"` or `"macro_tripartite"`, `only_exposed=true`, `exclude_gravity=true`.
5. **S5 Landscape, Lighting & Interior**: Add climate-appropriate custom botanical `tree`s / rocks / water, furnish interiors (`interior_structure(furnish=true)`), and place atmospheric lighting (`>= 4` sources).
6. **S6 Zero-Defect Verification**: Call `ouranos_resolve_world()` → `ouranos_inspect_region(mode="audit_craft")` → resolve every reported defect (floating clusters, leaks, flat walls, monotone surfaces) until `verdict == "PASS"` → visually inspect via `ouranos_capture_camera(preset="turnaround", quality="vanilla")` (color check) / `"cinematic"` → export via `ouranos_export_world`.
