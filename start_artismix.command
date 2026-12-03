#!/bin/bash
set -e
cd "$(dirname "$0")"

PORT=7860
BIN="./ouranos"
if [ -x "./target/release/ouranos" ]; then
  BIN="./target/release/ouranos"
fi
echo "=============================================================="
echo "  Ouranos v1.0.10 Open Source + Artismix"
echo "=============================================================="

(
  sleep 1.4
  open "http://127.0.0.1:${PORT}/" 2>/dev/null || true
) &

exec "${BIN}" serve --port "${PORT}"
