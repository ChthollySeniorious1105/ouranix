#!/bin/bash
set -e
cd "$(dirname "$0")"

PORT=7860
TCP_PORT=7861
echo "=============================================================="
echo "  Ouranix v1.4.2 Weak-Model Alive-Silhouette Edition (macOS Universal)"
echo "  Ouranix Studio 3D Viewport  : http://127.0.0.1:${PORT}/"
echo "  Pure-TCP Weak (推荐)  : tcp://127.0.0.1:${TCP_PORT} (ouranix_tcp.py / ./ouranix tcp)"
echo "  Default MCP (13-Tool) : http://127.0.0.1:${PORT}/mcp"
echo "  Flagship Override     : http://127.0.0.1:${PORT}/mcp?profile=full"
echo "=============================================================="

chmod +x ./ouranix 2>/dev/null || true

(
  sleep 1.4
  open "http://127.0.0.1:${PORT}/" 2>/dev/null || true
) &

exec ./ouranix serve --port "${PORT}" --tcp-port "${TCP_PORT}" --profile weak "$@"
