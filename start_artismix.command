#!/bin/bash
set -e
cd "$(dirname "$0")"

PORT=7860
echo "=============================================================="
echo "  Ouranos v1.1.3 Pro + Artismix (macOS Universal · Metal GPU)"
echo "  Artismix 3D Viewport : http://127.0.0.1:${PORT}/"
echo "  Ore UI Manual        : http://127.0.0.1:${PORT}/manual"
echo "  Native MCP Endpoint  : http://127.0.0.1:${PORT}/mcp"
echo "=============================================================="

chmod +x ./ouranos 2>/dev/null || true

(
  sleep 1.4
  open "http://127.0.0.1:${PORT}/" 2>/dev/null || true
) &

exec ./ouranos serve --port "${PORT}"
