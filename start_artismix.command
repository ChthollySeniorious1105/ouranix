#!/bin/bash
set -e
cd "$(dirname "$0")"

PORT=7860
TCP_PORT=7861
echo "=============================================================="
echo "  Ouranos v1.2.4 Pro + Artismix (macOS Universal · Metal GPU)"
echo "  Artismix 3D Viewport  : http://127.0.0.1:${PORT}/"
echo "  Ore UI Manual         : http://127.0.0.1:${PORT}/manual"
echo "  Flagship MCP (49)     : http://127.0.0.1:${PORT}/mcp"
echo "  Weak Pure-TCP (NDJSON): tcp://127.0.0.1:${TCP_PORT} (ouranos_tcp.py)"
echo "  Weak HTTP MCP (13)    : http://127.0.0.1:${PORT}/mcp?profile=weak"
echo "=============================================================="

chmod +x ./ouranos 2>/dev/null || true

(
  sleep 1.4
  open "http://127.0.0.1:${PORT}/" 2>/dev/null || true
) &

exec ./ouranos serve --port "${PORT}" --tcp-port "${TCP_PORT}" "$@"
