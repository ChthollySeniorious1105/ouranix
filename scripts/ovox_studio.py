"""Backward-compatible re-export shim for `ouranix_canvas.py`.

Prefer importing `OuranixCanvas` from `ouranix_canvas` in new scripts.
(`OVOX` refers to Ouranix's 4-byte binary voxel stream wire format `b"OVOX"`, not a separate brand.)
"""
from __future__ import annotations

try:
    from .ouranix_canvas import OuranixCanvas, OvoxCanvas, fbm2d, noise2d, smoothstep
except ImportError:
    from ouranix_canvas import OuranixCanvas, OvoxCanvas, fbm2d, noise2d, smoothstep  # type: ignore[no-redef]

__all__ = ["OuranixCanvas", "OvoxCanvas", "smoothstep", "noise2d", "fbm2d"]
