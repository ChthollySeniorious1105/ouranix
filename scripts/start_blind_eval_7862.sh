#!/usr/bin/env bash
set -euo pipefail
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$SCRIPT_DIR/.."
echo "Starting Ouranix L3 20-Task Blind Evaluation Web Server on http://0.0.0.0:7862/ ..."
exec python3 scripts/blind_eval_web.py --host 0.0.0.0 --port 7862 "$@"
