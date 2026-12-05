"""Ouranix High-Speed Binary Voxel Canvas (`ouranix_canvas.py`).

Streams procedural voxel stages directly into a live Ouranix Studio instance
at 10M+ blocks/sec using Ouranix's 4-byte binary wire format (`b"OVOX"`, `.ovox`).
"""
from __future__ import annotations

import json
import math
import os
import struct
import urllib.parse
import urllib.request
from pathlib import Path
from typing import Iterable


class OuranixCanvas:
    """High-speed in-memory procedural sculpting buffer streaming binary `.ovox` payloads to Ouranix Studio."""

    def __init__(
        self,
        base_url: str = "http://127.0.0.1:7860",
        world_id: str | None = None,
        auth_token: str | None = None,
    ) -> None:
        self.base_url = base_url.rstrip("/")
        # Target workflow world (None = currently active workflow). ALWAYS set this when building in a
        # dedicated world created via `ouranix_new_world(world_id=...)`, otherwise flush() writes elsewhere!
        self.world_id = world_id
        self.auth_token = (
            auth_token
            if auth_token is not None
            else (os.environ.get("OURANIX_AUTH_TOKEN") or os.environ.get("OURANOS_AUTH_TOKEN") or None)
        )
        self.pal_map: dict[str, int] = {"minecraft:air": 0}
        self.pal_list: list[str] = ["minecraft:air"]
        self.boxes: list[tuple[int, int, int, int, int, int, int]] = []
        # Flat list preserves exact overwrite order and encodes very fast
        self.voxels: list[tuple[int, int, int, int]] = []

    def _auth_headers(self, content_type: str) -> dict[str, str]:
        headers = {"Content-Type": content_type}
        if self.auth_token:
            headers["Authorization"] = f"Bearer {self.auth_token}"
        return headers

    def bid(self, spec: str) -> int:
        if spec in self.pal_map:
            return self.pal_map[spec]
        idx = len(self.pal_list)
        self.pal_map[spec] = idx
        self.pal_list.append(spec)
        return idx

    def set(self, x: int, y: int, z: int, b: int | str) -> None:
        pid = b if isinstance(b, int) else self.bid(b)
        self.voxels.append((int(x), int(y), int(z), pid))

    def fill(self, x0: int, y0: int, z0: int, x1: int, y1: int, z1: int, b: int | str) -> None:
        pid = b if isinstance(b, int) else self.bid(b)
        self.boxes.append((int(x0), int(y0), int(z0), int(x1), int(y1), int(z1), pid))

    def fill_voxels(self, x0: int, y0: int, z0: int, x1: int, y1: int, z1: int, b: int | str) -> None:
        """Append as voxels (guaranteed to overwrite earlier voxels in strict draw order)."""
        pid = b if isinstance(b, int) else self.bid(b)
        xa, xb = (x0, x1) if x0 <= x1 else (x1, x0)
        ya, yb = (y0, y1) if y0 <= y1 else (y1, y0)
        za, zb = (z0, z1) if z0 <= z1 else (z1, z0)
        app = self.voxels.append
        for y in range(ya, yb + 1):
            for z in range(za, zb + 1):
                for x in range(xa, xb + 1):
                    app((x, y, z, pid))

    def line3d(
        self,
        p0: tuple[float, float, float],
        p1: tuple[float, float, float],
        b: int | str,
        radius: float = 0.0,
    ) -> None:
        """Draw a guaranteed 6-connected 3D line or cylinder tube."""
        pid = b if isinstance(b, int) else self.bid(b)
        dx, dy, dz = p1[0] - p0[0], p1[1] - p0[1], p1[2] - p0[2]
        steps = max(1, int(math.ceil(max(abs(dx), abs(dy), abs(dz)) * 2.0)))
        ir = int(math.ceil(radius))
        px_prev = py_prev = pz_prev = None
        for i in range(steps + 1):
            t = i / float(steps)
            cx = int(round(p0[0] + dx * t))
            cy = int(round(p0[1] + dy * t))
            cz = int(round(p0[2] + dz * t))
            if ir <= 0:
                if px_prev is not None and (cx != px_prev or cy != py_prev or cz != pz_prev):
                    # 6-connected elbow bridge
                    if cx != px_prev and cy != py_prev:
                        self.voxels.append((cx, py_prev, pz_prev, pid))
                    if (cx != px_prev or cy != py_prev) and cz != pz_prev:
                        self.voxels.append((cx, cy, pz_prev, pid))
                self.voxels.append((cx, cy, cz, pid))
                px_prev, py_prev, pz_prev = cx, cy, cz
            else:
                r2 = radius * radius + 0.25
                for ox in range(-ir, ir + 1):
                    for oy in range(-ir, ir + 1):
                        for oz in range(-ir, ir + 1):
                            if ox * ox + oy * oy + oz * oz <= r2:
                                self.voxels.append((cx + ox, cy + oy, cz + oz, pid))

    def to_bytes(self) -> bytes:
        """Encode buffered boxes + voxels in Ouranix's binary voxel wire format (`b'OVOX'`)."""
        chunks: list[bytes] = [b"OVOX", struct.pack("<I", len(self.pal_list))]
        for s in self.pal_list:
            sb = s.encode("utf-8")
            chunks.append(struct.pack("<H", len(sb)))
            chunks.append(sb)
        chunks.append(struct.pack("<I", len(self.boxes)))
        pack_box = struct.Struct("<iiiiiiH").pack
        for bx in self.boxes:
            chunks.append(pack_box(*bx))
        chunks.append(struct.pack("<I", len(self.voxels)))
        pack_vox = struct.Struct("<iiiH").pack
        for vx in self.voxels:
            chunks.append(pack_vox(*vx))
        return b"".join(chunks)

    def clear_buf(self) -> None:
        self.boxes.clear()
        self.voxels.clear()

    def flush(self, label: str = "程序化雕刻", save_ovox: Path | None = None) -> dict:
        """Stream current sculpted stage live into Ouranix Studio in milliseconds."""
        raw = self.to_bytes()
        if save_ovox is not None:
            save_ovox.parent.mkdir(parents=True, exist_ok=True)
            save_ovox.write_bytes(raw)
        url = f"{self.base_url}/api/voxel_bin?label={urllib.parse.quote(label)}"
        if self.world_id:
            url += f"&world={urllib.parse.quote(self.world_id)}"
        req = urllib.request.Request(
            url,
            data=raw,
            headers=self._auth_headers("application/octet-stream"),
            method="POST",
        )
        with urllib.request.urlopen(req, timeout=180) as r:
            res = json.loads(r.read().decode("utf-8"))
        self.clear_buf()
        return res

    def mcp_call(self, name: str, arguments: dict) -> dict:
        """Call any Ouranix MCP tool from Python (e.g. `ouranix_query_surface` to align builds with terrain)."""
        if self.world_id and "world_id" not in arguments:
            arguments = {**arguments, "world_id": self.world_id}
        body = json.dumps(
            {"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": name, "arguments": arguments}}
        ).encode("utf-8")
        req = urllib.request.Request(
            f"{self.base_url}/mcp",
            data=body,
            headers=self._auth_headers("application/json"),
            method="POST",
        )
        with urllib.request.urlopen(req, timeout=180) as r:
            return json.loads(r.read().decode("utf-8"))


# Backward-compatible class alias for legacy scripts importing `OvoxCanvas`
OvoxCanvas = OuranixCanvas


# Fast deterministic 2D value-noise + fBm helpers for sculpted natural cliffs & crags
def _hash2(ix: int, iz: int, seed: int) -> float:
    n = (ix * 374761393 + iz * 668265263 + seed * 1442695041) & 0xFFFFFFFF
    n = ((n ^ (n >> 13)) * 1274126177) & 0xFFFFFFFF
    n = n ^ (n >> 16)
    return (n & 0xFFFF) / 65535.0


def smoothstep(edge0: float, edge1: float, x: float) -> float:
    if edge1 == edge0:
        return 0.0 if x < edge0 else 1.0
    t = max(0.0, min(1.0, (x - edge0) / (edge1 - edge0)))
    return t * t * (3.0 - 2.0 * t)


def noise2d(x: float, z: float, seed: int = 1337) -> float:
    ix = math.floor(x)
    iz = math.floor(z)
    fx = x - ix
    fz = z - iz
    ux = fx * fx * (3.0 - 2.0 * fx)
    uz = fz * fz * (3.0 - 2.0 * fz)
    a = _hash2(ix, iz, seed)
    b = _hash2(ix + 1, iz, seed)
    c = _hash2(ix, iz + 1, seed)
    d = _hash2(ix + 1, iz + 1, seed)
    return (a * (1.0 - ux) + b * ux) * (1.0 - uz) + (c * (1.0 - ux) + d * ux) * uz


def fbm2d(x: float, z: float, octaves: Iterable[tuple[float, float]], seed: int = 1337) -> float:
    val = 0.0
    norm = 0.0
    for i, (scale, amp) in enumerate(octaves):
        val += (noise2d(x / scale, z / scale, seed + i * 97) * 2.0 - 1.0) * amp
        norm += amp
    return val / max(1e-6, norm)


__all__ = ["OuranixCanvas", "OvoxCanvas", "smoothstep", "noise2d", "fbm2d"]
