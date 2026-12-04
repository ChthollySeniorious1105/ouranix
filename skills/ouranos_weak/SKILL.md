---
name: ouranos_weak
description: Ouranos v1.2.3 Alive-Silhouette Weak-Model Guided Skill (Pure-TCP Code-First `127.0.0.1:7861` + HTTP `?profile=weak` fallback). Zero hardcoded architectural samples or palettes — combines Pure-TCP parametric Python, CIELAB `palette_harmony`, sweeping curved roofs, breathable porches/jetties/balconies, sinuous `sculpt_stream`, organic `soften_edges`, and 5 numerical Liveliness Gates + 3-panel ASCII Skyline sight so even fast/weak models create sculpted, poetic, alive ("灵动") architecture in ANY style.
---

# Ouranos v1.2.3 Alive-Silhouette Protocol (Pure-TCP First · Zero Hardcoded Samples)

## 0. Transport Choice (Always Prefer Pure-TCP Code-First when you have Python/Shell!)
1. **Pure-TCP Mode (RECOMMENDED)**: connect directly to `127.0.0.1:7861` via the bundled stdlib-only `ouranos_tcp.py` (`OuranosTCP`) or `ouranos tcp`. Every write streams live to Artismix (`http://127.0.0.1:7860/`) with zero MCP overhead.
2. **HTTP MCP Fallback** (for non-shell clients): `http://127.0.0.1:7860/mcp?profile=weak` (`start_artismix_weak.bat` / `.command`).

---

## 1. The 5 Universal Laws of Alive Architecture (灵动五律 — Zero Preset Styles!)
**NEVER stop at a single rectangular box with a flat triangle roof!** Master builds look *alive* because of 5 measurable geometric & perceptual laws (valid across EVERY culture, era, and genre — you invent the theme, palette anchor, and layout yourself):

1. **Law 1 · Color Science First (`c.palette_harmony`)**:
   - Pick **YOUR OWN** thematic anchor color (Hex or real MC block) + harmony mode (`analogous` | `complementary_muted` | `split_complementary` | `earth_tonal`) + `roof_tone` (`darker` | `lighter` | `accent_hue`).
   - Call `pal = c.palette_harmony(anchor=..., harmony=..., contrast="balanced")` so CIELAB computes non-clashing `foundation`, `wall`, `wall_ramp`, `trim`, `roof`, `roof_ramp`, `accent`, and `road_ramp` from the live atlas!
2. **Law 2 · Asymmetric Multi-Tier Massing (Never One Rectangle!)**:
   - Compose **at least 3 interlocking or clustered masses at >= 3 distinct height tiers** (e.g., tall primary volume + lower offset side wing + slender tower/pavilion/gatehouse + connecting colonnade or angled `c.rotated(..., yaw=30)` belvedere).
   - Target `audit_craft` metrics: **`silhouette_tiers >= 3`** and **`footprint_boxiness <= 78%`**.
3. **Law 3 · Sweeping Curves & Diagonal Tension**:
   - **Avoid flat boxy `roof_gable` as your only roof!** Use expressive curved roofs:
     - `c.roof_curved(..., profile="concave"|"ogee"|"convex"|"mansard"|"onion", roof_type="hip_and_gable"|"hip"|"gable"|"pyramid", footprint="rect"|"polygon"|"cross"|"ellipse", overhang=2.5, corner_lift=1.5)`
     - `c.roof_multi_wing(...)` for L/T/U/cruciform intersecting roofs with real roof valleys
     - `c.roof_east_asian(...)` for sweeping multi-rafter curved eaves (pass YOUR OWN blocks!)
   - Break 100% axis-alignment with at least one curved/angled feature: `c.curve(...)` (Bézier/catenary arch or bridge), `c.rotated(...)` (15°–45° pavilion/tower), sinuous `c.stream(...)`, or winding `c.path(...)`.
4. **Law 4 · Breathable Grey-Space (虚实对比 / 灰空间)**:
   - Carve deep shadow pockets so buildings breathe: enable **`porch_side="south"`** (open pillared veranda + entry steps), **`jetty=True`** (cantilevered upper story on corbels), **`balcony_side="east"`**, **`c.colonnade(...)`**, and generous roof overhangs (`overhang >= 2`).
   - Target `audit_craft` metrics: **`overhang_and_void_pct >= 10%`** and **`subblock_sculpt_pct >= 16%`**.
5. **Law 5 · Living Ground, Edge-Softening & Honest Silhouette Sight**:
   - Sculpt natural ground height variation (`hill` + `center_plaza_r`), weave a sinuous `c.stream(points=[...])` + arched `c.bridge(...)` or winding `c.path(...)`, layer tall + mid-height custom `c.tree(...)` + `c.rock(...)`, and finish with **`c.soften_edges(foliage=[...], accents=[...], vines=...)`** to dissolve every hard 90° wall-ground joint!
   - Paint natural weathering (`c.replace(..., to_palette=pal["wall_ramp"], gradient_mode="baked_ao", only_exposed=True, exclude_gravity=True)`).
   - Run **`c.auto_repair()` → `c.audit("audit_craft")`** and **READ `silhouette_ascii` (`top_footprint`, `front_skyline`, `side_skyline`) + `liveliness_score`**! Even without image vision, the ASCII skyline proves immediately whether your silhouette is sculpted and alive.

---

## 2. Clean Pure-TCP Execution Skeleton (Fill With YOUR Own Theme & Math)
```python
from ouranos_tcp import OuranosTCP

with OuranosTCP("127.0.0.1", 7861, world="my_build") as c:
    c.new_world("my_build")
    # 1. Compute YOUR harmonious palette in CIELAB (zero hardcoded styles!)
    pal = c.palette_harmony(anchor="<YOUR_HEX_OR_BLOCK>", harmony="analogous")["data"]

    # 2. Ground + undulating terrain + sinuous water spine
    site = c.terrain(part_id="site", profile="hill", cx=0, cz=0, rx=44, rz=44, base_y=64, center_plaza_r=22, center_plaza_y=64)
    y0 = 64

    # 3. Asymmetric multi-tier volumes with breathable grey-space (porch + jetty + wing + tower/rotated pavilion)
    main = c.hall(part_id="main", cx=0, y=y0, cz=-4, w=15, h=11, d=11,
                  wall=pal["wall"], trim=pal["trim"], foundation=pal["foundation"],
                  porch_side="south", jetty=True, balcony_side="east", see=True)
    wing = c.hall(part_id="wing", cx=-11, y=y0, cz=2, w=9, h=7, d=9,
                  wall=pal["wall"], trim=pal["trim"], foundation=pal["foundation"])
    tower = c.tower(part_id="tower", cx=10, y=y0, cz=-8, r_bottom=4.2, r_top=3.6, h=16,
                    wall=pal["wall"], trim=pal["trim"], foundation=pal["foundation"])

    # 4. Sweeping curved roofs anchored to EXACT `part["roof_y"]` (zero floating / poke-through!)
    c.roof_curved(part_id="main_roof", cx=0, y=main["part"]["roof_y"], cz=-4, w=17, d=13, h=8,
                  roof=pal["roof"], trim=pal["trim"], profile="concave", overhang=2.5, corner_lift=1.5)
    c.roof_curved(part_id="wing_roof", cx=-11, y=wing["part"]["roof_y"], cz=2, w=11, d=11, h=5,
                  roof=pal["roof"], trim=pal["trim"], profile="concave", overhang=2.0)
    c.roof_curved(part_id="tower_roof", cx=10, y=tower["part"]["roof_y"], cz=-8, w=9, d=9, h=8,
                  roof=pal["roof"], trim=pal["trim"], profile="ogee", footprint="polygon", sides=8, overhang=1.8)

    # 5. Weathering + living stream/bridge + layered trees/rocks + edge-softening
    c.replace(from_block=pal["wall"], to_palette=pal["wall_ramp"], gradient_mode="baked_ao", only_exposed=True, exclude_gravity=True)
    c.stream(points=[[-24, 14], [-8, 18], [8, 12], [24, 17]], width=3.8, depth=2)
    c.bridge(x0=-1, z0=10, x1=3, z1=20, y=y0)
    c.soften_edges(foliage=["<YOUR_LEAVES>[persistent=true]", "moss_carpet", "fern"], accents=["lantern"], density=0.5)

    # 6. Deterministic repair + numerical & ASCII Skyline gate + visual verify + export
    c.measure_parts()
    c.auto_repair(dry_run=False, max_float_size=6)
    rep = c.audit("audit_craft")["data"]
    print(rep["verdict"], "craft=", rep["craft_score"], "liveliness=", rep["metrics"]["liveliness_score"])
    print("\n".join(rep["silhouette_ascii"]["front_skyline"]))
    c.see(mode="vanilla", preset="hero_3q")
    c.export("my_build_out", fmt="litematic")
```

## 3. Non-Negotiable `receipt.v2` Discipline
- Read `verdict` (`pass | fail | degraded`), NEVER assume `ok: true` means done.
- Fix EVERY reported defect in `defects` (`FLOATING_BLOCKS`, `ENCLOSURE_LEAKS`, `FLAT_MONOLITHIC_WALL`, `FLAT_MONOLITHIC_SKYLINE`, `RIGID_RECTANGULAR_FOOTPRINT`, `LACKS_BREATHABLE_GREY_SPACE`, `STIFF_FULLCUBE_GEOMETRY`, `PALETTE_CHROMA_CLASH`, `MONOTONE_WALL_NO_WEATHERING`, `INSUFFICIENT_LIGHTING`, `NO_BOTANICAL_LANDSCAPE`) until `verdict == "PASS"`.
- Use `c.mark("before_edit")` before risky passes and `c.revert("before_edit")` if the silhouette worsens.
