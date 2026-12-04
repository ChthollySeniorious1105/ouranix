#!/usr/bin/env python3
"""
Ouranos v1.2.2 Zero-Dependency Pure-TCP Client SDK (`ouranos_tcp.py`)

Connects directly to Ouranos's native NDJSON TCP port (default 127.0.0.1:7861) using ONLY Python's
standard library (`socket`, `json`). Zero MCP protocol overhead, zero third-party packages, real-time
sync with Artismix 3D Web Viewport (http://127.0.0.1:7860/).

Key features for Weak / Fast / Coding models:
  - Write clean parametric Python (variables, math, loops, functions) instead of guessing raw coords
  - Every write op returns exact spatial anchors: `part["bounds"]`, `part["roof_y"]`, `part["north_z"]`, etc.
  - `see=True` on any build step saves a low-token 560x315 preview PNG with automatic frame-hash dedup
  - `c.see(mode="parts_color")` renders a per-component highlight diagnostic view without mutating the world
  - `c.measure_parts()` checks pairwise contacts / clashes / isolated parts arithmetically
  - `c.auto_repair()` deterministically seals roof/wall seams and cleans stray floating debris
  - Compact `receipt.v2` three-state responses (`verdict`: `pass` | `fail` | `degraded`)
"""

import json
import socket
import sys
from typing import Any, Dict, List, Optional


class OuranosTCPError(RuntimeError):
    pass


class OuranosTCP:
    def __init__(
        self,
        host: str = "127.0.0.1",
        port: int = 7861,
        world: Optional[str] = None,
        timeout: float = 120.0,
    ):
        self.host = host
        self.port = int(port)
        self.world = world
        self.timeout = float(timeout)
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

    def __enter__(self) -> "OuranosTCP":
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
            raise OuranosTCPError("Ouranos TCP connection closed unexpectedly.")
        resp = json.loads(line)
        if check and resp.get("verdict") == "fail":
            raise OuranosTCPError(f"[{op}] verdict=fail: {resp.get('summary')}")
        return resp

    # ── Ergonomic Wrappers (Zero Hardcoded Architectural Samples!) ──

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

    def fill(self, x0: int, y0: int, z0: int, x1: int, y1: int, z1: int, block: str, *, part_id: Optional[str] = None, **kw: Any) -> Dict[str, Any]:
        return self.call(
            "fill_box",
            {"x0": x0, "y0": y0, "z0": z0, "x1": x1, "y1": y1, "z1": z1, "block": block, **kw},
            part_id=part_id,
        )

    def set_blocks(self, blocks: List[Dict[str, Any]], *, part_id: Optional[str] = None, **kw: Any) -> Dict[str, Any]:
        return self.call("set_blocks", {"blocks": blocks, **kw}, part_id=part_id)

    def replace(self, **kw: Any) -> Dict[str, Any]:
        return self.call("replace_blocks", kw)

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

    def see(
        self,
        mode: str = "vanilla",
        preset: str = "hero_3q",
        width: int = 560,
        height: int = 315,
        force: bool = False,
    ) -> Dict[str, Any]:
        return self.call("see", {"mode": mode, "preset": preset, "width": width, "height": height, "force": force})

    def export(self, name: str, fmt: str = "world", **kw: Any) -> Dict[str, Any]:
        return self.call("export_world", {"name": name, "format": fmt, **kw})


def _cli() -> int:
    """Quick CLI: `python ouranos_tcp.py '{\"op\":\"status\"}'` or pipe NDJSON via stdin."""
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
    with OuranosTCP(host=host, port=port) as client:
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


if __name__ == "__main__":
    raise SystemExit(_cli())
