#!/bin/bash
set -e
cd "$(dirname "$0")"

PORT=7860
echo "=============================================================="
echo "  Ouranos v1.2.0 Weak-Model Guided Edition (macOS Universal)"
echo "  Artismix 3D Viewport  : http://127.0.0.1:${PORT}/"
echo "  Default MCP (12-Tool) : http://127.0.0.1:${PORT}/mcp"
echo "  Flagship Override     : http://127.0.0.1:${PORT}/mcp?profile=full"
echo "=============================================================="

chmod +x ./ouranos 2>/dev/null || true

(
  sleep 1.4
  open "http://127.0.0.1:${PORT}/" 2>/dev/null || true
) &

exec ./ouranos serve --port "${PORT}" --profile weak
