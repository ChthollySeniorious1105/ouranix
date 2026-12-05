#!/bin/bash
set -e
cd "$(dirname "$0")"

PORT=7860
TCP_PORT=7861
echo "=============================================================="
echo "  Ouranix v1.2.4 Pro (macOS Universal · Metal GPU)"
echo "  Ouranix Studio 3D Viewport  : http://127.0.0.1:${PORT}/"
echo "  Ore UI Manual         : http://127.0.0.1:${PORT}/manual"
echo "  Flagship MCP (49)     : http://127.0.0.1:${PORT}/mcp"
echo "  Weak Pure-TCP (NDJSON): tcp://127.0.0.1:${TCP_PORT} (ouranix_tcp.py)"
echo "  Weak HTTP MCP (13)    : http://127.0.0.1:${PORT}/mcp?profile=weak"
echo "=============================================================="

chmod +x ./ouranix 2>/dev/null || true

(
  sleep 1.4
  open "http://127.0.0.1:${PORT}/" 2>/dev/null || true
) &

exec ./ouranix serve --port "${PORT}" --tcp-port "${TCP_PORT}" "$@"
