#!/usr/bin/env python3
"""
Ouranix v1.5.0 Zero-Dependency Pure-TCP Client SDK (`ouranix_tcp.py`)

Connects directly to Ouranix's native NDJSON TCP port (default 127.0.0.1:7861) using only Python's
standard library (`socket`, `json`). Syncs live with Ouranix Studio (http://127.0.0.1:7860/).

Key helpers:
  - `c.palette_harmony(anchor, ...)` : CIELAB palette solver over the live atlas
  - `c.hall(..., porch_side=..., jetty=..., balcony_side=...)` : structured volumes with porch/jetty/balcony
  - `c.roof_curved(...)` / `c.roof_multi_wing(...)` / `c.roof_east_asian(...)` : curved roof compilers
  - `c.rotated(...)` & `c.curve(...)` : rotated structures & Bézier/catenary curves
  - `c.stream(points, ...)` & `c.soften_edges(...)` : curved water streams & edge transitions
  - `c.audit("audit_craft")` / `c.assert_craft_pass()` : structural + heuristic craft gate
"""

import json
import os
import socket
import sys
from typing import Any, Dict, List, Optional


class OuranixTCPError(RuntimeError):
    pass


# Backward-compatibility alias for legacy scripts importing OuranosTCPError
OuranosTCPError = OuranixTCPError


class OuranixTCP:
    def __init__(
        self,
        host: str = "127.0.0.1",
        port: int = 7861,
        world: Optional[str] = None,
        timeout: float = 120.0,
        token: Optional[str] = None,
    ):
        self.host = host
        self.port = int(port)
        self.world = world
        self.timeout = float(timeout)
        self.token = token or os.environ.get("OURANIX_AUTH_TOKEN") or os.environ.get("OURANOS_AUTH_TOKEN")
        self._sock: Optional[socket.socket] = None
        self._rfile = None
        self._req_id = 0
        self.connect()

    def connect(self) -> None:
        self.close()
        s = socket.create_connection((self.host, self.port), timeout=self.timeout)
        s.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
        self._sock = s
        self._rfile = s.makefile("r", encoding="utf-8", newline="\n")
        if self.token:
            self.call("auth", {"token": self.token}, check=True)

    def close(self) -> None:
        if self._rfile is not None:
            try:
                self._rfile.close()
            except Exception:
                pass
            self._rfile = None
        if self._sock is not None:
            try:
                self._sock.close()
            except Exception:
                pass
            self._sock = None

    def __enter__(self) -> "OuranixTCP":
        return self

    def __exit__(self, exc_type, exc, tb) -> None:
        self.close()

    def call(
        self,
        op: str,
        args: Optional[Dict[str, Any]] = None,
        *,
        part_id: Optional[str] = None,
        see: bool = False,
        see_mode: str = "vanilla",
        see_preset: str = "hero_3q",
        world: Optional[str] = None,
        check: bool = False,
    ) -> Dict[str, Any]:
        if self._sock is None or self._rfile is None:
            self.connect()
        self._req_id += 1
        frame: Dict[str, Any] = {
            "id": self._req_id,
            "op": op,
            "args": dict(args or {}),
        }
        w = world or self.world
        if w:
            frame["world"] = w
        if part_id:
            frame["part_id"] = part_id
        if see:
            frame["see"] = True
            frame["see_mode"] = see_mode
            frame["see_preset"] = see_preset

        payload = (json.dumps(frame, ensure_ascii=False) + "\n").encode("utf-8")
        assert self._sock is not None and self._rfile is not None
        self._sock.sendall(payload)
        line = self._rfile.readline()
        if not line:
            raise OuranixTCPError("Ouranix TCP connection closed unexpectedly.")
        resp = json.loads(line)
        if check and resp.get("verdict") == "fail":
            raise OuranixTCPError(f"[{op}] verdict=fail: {resp.get('summary')}")
        return resp

    # ── Session, Discovery & Pure CIELAB Color Science ──

    def ping(self) -> Dict[str, Any]:
        return self.call("ping")

    def status(self) -> Dict[str, Any]:
        return self.call("status")

    def catalog(self, family: Optional[str] = None) -> Dict[str, Any]:
        return self.call("catalog", {"family": family} if family else {})

    def new_world(self, name: str, mc_version: str = "1.21.11", **kw: Any) -> Dict[str, Any]:
        if not self.world:
            self.world = name
        return self.call("new_world", {"name": name, "mc_version": mc_version, **kw})

    def blocks(self, query: str = "", color: str = "", limit: int = 24, **kw: Any) -> Dict[str, Any]:
        a: Dict[str, Any] = {"limit": limit, **kw}
        if query:
            a["query"] = query
        if color:
            a["color"] = color
        return self.call("list_mod_blocks", a)

    def palette_harmony(
        self,
        anchor: str,
        *,
        harmony: str = "analogous",
        contrast: str = "balanced",
        roof_tone: str = "darker",
        exclude_gravity: bool = True,
    ) -> Dict[str, Any]:
        """Solve a perceptually harmonized architectural palette in CIELAB from YOUR chosen anchor color or block."""
        return self.call(
            "palette_harmony",
            {
                "anchor": anchor,
                "harmony": harmony,
                "contrast": contrast,
                "roof_tone": roof_tone,
                "exclude_gravity": exclude_gravity,
            },
        )

    # ── Grounding & Sculptural Architectural Volumes (Zero Hardcoded Presets!) ──

    def terrain(self, part_id: str = "site", see: bool = False, **kw: Any) -> Dict[str, Any]:
        return self.call("sculpt_terrain", kw, part_id=part_id, see=see)

    def build(
        self,
        kind: str,
        *,
        part_id: Optional[str] = None,
        see: bool = False,
        see_mode: str = "vanilla",
        **kw: Any,
    ) -> Dict[str, Any]:
        return self.call(
            "build_structure",
            {"kind": kind, **kw},
            part_id=part_id,
            see=see,
            see_mode=see_mode,
        )

    def hall(self, *, part_id: Optional[str] = None, see: bool = False, **kw: Any) -> Dict[str, Any]:
        """Material-neutral sculpted hall supporting `porch_side`, `jetty=True`, `balcony_side`, `arch_door`."""
        return self.build("hall_box", part_id=part_id, see=see, **kw)

    def tower(self, *, part_id: Optional[str] = None, see: bool = False, **kw: Any) -> Dict[str, Any]:
        return self.build("cyl_tower", part_id=part_id, see=see, **kw)

    def facade(self, *, part_id: Optional[str] = None, see: bool = False, **kw: Any) -> Dict[str, Any]:
        """CGA tripartite multi-story architectural facade with arcades, recessed windows & cornices."""
        return self.build("cga_facade", part_id=part_id, see=see, **kw)

    def colonnade(self, *, part_id: Optional[str] = None, see: bool = False, **kw: Any) -> Dict[str, Any]:
        return self.build("colonnade", part_id=part_id, see=see, **kw)

    def vault(self, *, part_id: Optional[str] = None, see: bool = False, **kw: Any) -> Dict[str, Any]:
        """Parametric 3D vault / ribbed arch / dome (`barrel|groin|ribbed|dome`) with optional tracery."""
        return self.build("parametric_vault", part_id=part_id, see=see, **kw)

    def roof_curved(
        self,
        *,
        part_id: Optional[str] = None,
        see: bool = False,
        profile: str = "concave",
        roof_type: str = "hip_and_gable",
        overhang: float = 2.0,
        thickness: int = 2,
        **kw: Any,
    ) -> Dict[str, Any]:
        """Smooth mathematical curved roof (`concave|ogee|convex|mansard|onion`, `rect|polygon|cross|ellipse`)."""
        return self.build(
            "parametric_roof",
            part_id=part_id,
            see=see,
            profile=profile,
            roof_type=roof_type,
            overhang=overhang,
            thickness=thickness,
            **kw,
        )

    def roof_multi_wing(self, *, part_id: Optional[str] = None, see: bool = False, **kw: Any) -> Dict[str, Any]:
        """True intersecting L/T/U/cruciform multi-wing roof with valleys & ridges."""
        return self.build("multi_wing_roof", part_id=part_id, see=see, **kw)

    def roof_east_asian(self, *, part_id: Optional[str] = None, see: bool = False, **kw: Any) -> Dict[str, Any]:
        """Scale-proportional sweeping curved eave roof (supports custom model roof/trim/rafter blocks)."""
        return self.build("east_asian_roof", part_id=part_id, see=see, **kw)

    def rotated(
        self,
        kind: str,
        *,
        part_id: Optional[str] = None,
        see: bool = False,
        **kw: Any,
    ) -> Dict[str, Any]:
        """Watertight oblique-angle (`yaw=15..45`) pavilion, tower, arch wall, or bridge."""
        return self.call("build_rotated", {"kind": kind, **kw}, part_id=part_id, see=see)

    def curve(
        self,
        points: List[List[float]],
        *,
        curve_type: str = "bezier",
        cross_section: str = "arch_rib",
        part_id: Optional[str] = None,
        see: bool = False,
        **kw: Any,
    ) -> Dict[str, Any]:
        """3D Bézier / catenary / helix sculptural arch, bridge rib, curved wall, or walkway."""
        return self.call(
            "sculpt_curve",
            {"points": points, "curve_type": curve_type, "cross_section": cross_section, **kw},
            part_id=part_id,
            see=see,
        )

    # ── Organic Water, Botanical Framing & Edge-Softening ──

    def stream(
        self,
        points: List[List[float]],
        *,
        width: float = 3.6,
        depth: int = 2,
        part_id: str = "stream",
        see: bool = False,
        **kw: Any,
    ) -> Dict[str, Any]:
        """Carve a sinuous Bézier waterway/pond with terraced banks, boulders & shoreline flora."""
        return self.call(
            "sculpt_stream",
            {"points": points, "width": width, "depth": depth, **kw},
            part_id=part_id,
            see=see,
        )

    def bridge(self, *, kind: str = "garden_bridge", part_id: Optional[str] = None, see: bool = False, **kw: Any) -> Dict[str, Any]:
        return self.build(kind, part_id=part_id, see=see, **kw)

    def tree(self, *, part_id: Optional[str] = None, see: bool = False, **kw: Any) -> Dict[str, Any]:
        return self.build("tree", part_id=part_id, see=see, **kw)

    def rock(self, *, part_id: Optional[str] = None, see: bool = False, **kw: Any) -> Dict[str, Any]:
        return self.build("garden_rock", part_id=part_id, see=see, **kw)

    def waterfall(self, *, part_id: Optional[str] = None, see: bool = False, **kw: Any) -> Dict[str, Any]:
        return self.build("waterfall", part_id=part_id, see=see, **kw)

    def path(self, *, part_id: Optional[str] = None, see: bool = False, **kw: Any) -> Dict[str, Any]:
        return self.build("garden_path", part_id=part_id, see=see, **kw)

    def soften_edges(
        self,
        *,
        foliage: Optional[List[str]] = None,
        accents: Optional[List[str]] = None,
        vines: Optional[str] = None,
        density: float = 0.45,
        part_id: str = "edge_soften",
        see: bool = False,
        **kw: Any,
    ) -> Dict[str, Any]:
        """Organically soften sharp 90° wall-ground junctions & concave exterior corners using YOUR chosen blocks."""
        a: Dict[str, Any] = {"density": density, **kw}
        if foliage is not None:
            a["foliage"] = foliage
        if accents is not None:
            a["accents"] = accents
        if vines is not None:
            a["vines"] = vines
        return self.call("soften_edges", a, part_id=part_id, see=see)

    def design_choice(self, action: str, **kw: Any) -> Dict[str, Any]:
        """Engine-side design branch drafter & dual-end human decision protocol (`draft|ask|await|answer|cancel|list`)."""
        return self.call("design_choice", {"action": action, **kw})

    # ── Low-Level Primitives, Weathering, Pipe & Verification ──

    def fill(self, x0: int, y0: int, z0: int, x1: int, y1: int, z1: int, block: str, *, part_id: Optional[str] = None, **kw: Any) -> Dict[str, Any]:
        return self.call(
            "fill_box",
            {"x0": x0, "y0": y0, "z0": z0, "x1": x1, "y1": y1, "z1": z1, "block": block, **kw},
            part_id=part_id,
        )

    def set_blocks(self, blocks: List[Dict[str, Any]], *, part_id: Optional[str] = None, **kw: Any) -> Dict[str, Any]:
        return self.call("set_blocks", {"blocks": blocks, **kw}, part_id=part_id)

    def replace(self, from_block: Optional[str] = None, to_block: Optional[str] = None, **kw: Any) -> Dict[str, Any]:
        a = dict(kw)
        if from_block is not None and "from" not in a:
            a["from"] = from_block
        if to_block is not None and "to" not in a:
            a["to"] = to_block
        elif "to_block" in a and "to" not in a:
            a["to"] = a.pop("to_block")
        if "from_block" in a and "from" not in a:
            a["from"] = a.pop("from_block")
        return self.call("replace_blocks", a)

    def eval_sculpt(self, bounds: List[int], script: str, *, part_id: Optional[str] = None, see: bool = False) -> Dict[str, Any]:
        return self.call("eval_sculpt", {"bounds": bounds, "script": script}, part_id=part_id, see=see)

    def pipe(self, steps: List[Dict[str, Any]], *, see: bool = False, see_mode: str = "vanilla") -> Dict[str, Any]:
        return self.call("pipe", {"steps": steps}, see=see, see_mode=see_mode)

    def parts(self) -> Dict[str, Any]:
        return self.call("parts")

    def measure_parts(self) -> Dict[str, Any]:
        return self.call("measure_parts")

    def mark(self, label: str = "checkpoint") -> Dict[str, Any]:
        return self.call("txn_mark", {"label": label})

    def revert(self, label: str = "checkpoint") -> Dict[str, Any]:
        return self.call("txn_revert", {"label": label})

    def resolve(self, auto_seal_roof: bool = True, auto_seal_seams: bool = True, **kw: Any) -> Dict[str, Any]:
        return self.call("resolve_world", {"auto_seal_roof": auto_seal_roof, "auto_seal_seams": auto_seal_seams, **kw})

    def auto_repair(self, dry_run: bool = False, max_float_size: int = 4, see: bool = False) -> Dict[str, Any]:
        return self.call("auto_repair", {"dry_run": dry_run, "max_float_size": max_float_size}, see=see)

    def audit(self, mode: str = "audit_craft", **kw: Any) -> Dict[str, Any]:
        return self.call("inspect_region", {"mode": mode, **kw})

    def set_intent(self, **intent: Any) -> Dict[str, Any]:
        """Declare verifiable architectural commitments (Intent Ledger) for the active world."""
        return self.call("inspect_region", {"mode": "set_intent", "intent": intent})

    def set_refspec(self, **refspec: Any) -> Dict[str, Any]:
        """Lock/calibrate persisted reference specification (`projects/<world_id>/refspec.json`)."""
        return self.call("inspect_region", {"mode": "set_refspec", "refspec": refspec})

    def get_refspec(self) -> Dict[str, Any]:
        """Read active persisted reference specification (`refspec.json`) for the active world."""
        return self.call("inspect_region", {"mode": "get_refspec"})

    def analyze_ref(
        self,
        reference_image: str,
        *,
        ref_view: str = "all",
        images: str = "paths",
        width: int = 1280,
        height: int = 840,
        pose: Optional[str] = None,
        **kw: Any,
    ) -> Dict[str, Any]:
        """Analyze a reference image, write `refspec.json`, and return image paths + clean JSON (zero base64 bloat)."""
        args: Dict[str, Any] = {
            "preset": "analyze_ref",
            "reference_image": reference_image,
            "ref_view": ref_view,
            "images": images,
            "width": width,
            "height": height,
            **kw,
        }
        if pose:
            args["pose"] = pose
        return self.call("capture_camera", args)

    def visual_hull(
        self,
        views: List[Dict[str, Any]],
        *,
        target_width: int = 24,
        images: str = "paths",
        pose: Optional[str] = None,
        **kw: Any,
    ) -> Dict[str, Any]:
        """Compute orthographic visual hull (refuses unknown/3-4 poses and degrades cleanly to structure-only)."""
        args: Dict[str, Any] = {
            "preset": "visual_hull",
            "views": views,
            "target_width": target_width,
            "images": images,
            **kw,
        }
        if pose:
            args["pose"] = pose
        return self.call("capture_camera", args)

    def compare_variants(self, variant_a: str = "current", variant_b: str = "", **kw: Any) -> Dict[str, Any]:
        """Pairwise A/B evaluation comparing two saved DesignVariants (or 'current' vs a variant)."""
        return self.call("inspect_region", {"mode": "compare_variants", "variant_a": variant_a, "variant_b": variant_b, **kw})

    def assert_craft_pass(self, **kw: Any) -> Dict[str, Any]:
        """Run `audit_craft` and raise OuranixTCPError if verdict != PASS (fail-loud gate)."""
        resp = self.audit("audit_craft", **kw)
        data = resp.get("data") if isinstance(resp.get("data"), dict) else {}
        verdict_raw = data.get("verdict") or resp.get("verdict") or "UNKNOWN"
        verdict_up = str(verdict_raw).upper()
        if verdict_up != "PASS":
            defects = data.get("defects") or resp.get("top_defects") or []
            defs = "; ".join(
                f"{d.get('code', 'DEFECT')}: {d.get('message') or d.get('fix_hint') or d}"
                for d in defects
                if isinstance(d, dict)
            )
            detail = defs or str(resp.get("summary") or data.get("message") or resp)
            budget = data.get("defect_budget") if isinstance(data.get("defect_budget"), dict) else {}
            budget_txt = budget.get("summary_ascii") or budget.get("summary") or ""
            suffix = f" [{budget_txt}]" if budget_txt else ""
            raise OuranixTCPError(f"audit_craft verdict={verdict_raw}{suffix}: {detail}")
        return data or resp

    def see(
        self,
        mode: str = "vanilla",
        preset: str = "hero_3q",
        width: int = 560,
        height: int = 315,
        force: bool = False,
    ) -> Dict[str, Any]:
        return self.call("see", {"mode": mode, "preset": preset, "width": width, "height": height, "force": force})

    def export(self, name: str, fmt: str = "world", *, check: bool = True, **kw: Any) -> Dict[str, Any]:
        return self.call("export_world", {"name": name, "format": fmt, **kw}, check=check)


def _cli() -> int:
    """Quick CLI: `python ouranix_tcp.py '{\"op\":\"status\"}'` or pipe NDJSON via stdin."""
    host = "127.0.0.1"
    port = 7861
    args = sys.argv[1:]
    idx = 0
    raw_cmds: List[str] = []
    while idx < len(args):
        if args[idx] == "--host" and idx + 1 < len(args):
            host = args[idx + 1]
            idx += 2
        elif args[idx] == "--port" and idx + 1 < len(args):
            port = int(args[idx + 1])
            idx += 2
        else:
            raw_cmds.append(args[idx])
            idx += 1
    if not raw_cmds and not sys.stdin.isatty():
        raw_cmds = [ln.strip() for ln in sys.stdin if ln.strip()]
    if not raw_cmds:
        raw_cmds = ['{"op":"status"}']
    with OuranixTCP(host=host, port=port) as client:
        for raw in raw_cmds:
            req = json.loads(raw)
            op = req.pop("op", "status")
            part_id = req.pop("part_id", None)
            see = bool(req.pop("see", False))
            world = req.pop("world", None)
            inner = req.pop("args", req)
            resp = client.call(op, inner, part_id=part_id, see=see, world=world)
            print(json.dumps(resp, ensure_ascii=False))
    return 0


# Backward-compatibility alias for legacy scripts importing OuranosTCP
OuranosTCP = OuranixTCP


if __name__ == "__main__":
    raise SystemExit(_cli())
