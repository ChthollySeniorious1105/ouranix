#!/bin/sh
set -eu

SCRIPT_DIR=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
PORT=${OURANIX_PORT:-7860}
TCP_PORT=${OURANIX_TCP_PORT:-7861}
PROFILE=${OURANIX_PROFILE:-full}

if [ ! -x "$SCRIPT_DIR/ouranix" ]; then
    echo "Missing executable: $SCRIPT_DIR/ouranix (try chmod +x)" >&2
    exit 1
fi
printf '%s\n' "Ouranix Studio: http://127.0.0.1:$PORT/" \
    "Manual: http://127.0.0.1:$PORT/manual" \
    "MCP ($PROFILE): http://127.0.0.1:$PORT/mcp" \
    "Pure-TCP: 127.0.0.1:$TCP_PORT"

if [ "${OURANIX_NO_BROWSER:-0}" != "1" ]; then
    (
        sleep 1
        case "$(uname -s)" in
            Darwin) open "http://127.0.0.1:$PORT/" >/dev/null 2>&1 || true ;;
            Linux) if command -v xdg-open >/dev/null 2>&1; then
                xdg-open "http://127.0.0.1:$PORT/" >/dev/null 2>&1 || true
            fi ;;
        esac
    ) &
fi

exec "$SCRIPT_DIR/ouranix" serve --port "$PORT" --tcp-port "$TCP_PORT" --profile "$PROFILE" "$@"
