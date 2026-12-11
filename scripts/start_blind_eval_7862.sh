#!/usr/bin/env bash
set -euo pipefail
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
echo "Starting Ouranix L3 20-Task Blind Evaluation Web Server on http://0.0.0.0:7862/ ..."
if [[ -f "$SCRIPT_DIR/blind_eval_web.py" ]]; then
  cd "$SCRIPT_DIR"
  exec python3 blind_eval_web.py --host 0.0.0.0 --port 7862 "$@"
elif [[ -f "$SCRIPT_DIR/scripts/blind_eval_web.py" ]]; then
  cd "$SCRIPT_DIR"
  exec python3 scripts/blind_eval_web.py --host 0.0.0.0 --port 7862 "$@"
else
  cd "$SCRIPT_DIR/.."
  exec python3 scripts/blind_eval_web.py --host 0.0.0.0 --port 7862 "$@"
fi
