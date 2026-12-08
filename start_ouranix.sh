#!/bin/sh
set -eu

SCRIPT_DIR=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
PORT=${OURANIX_PORT:-7860}
TCP_PORT=${OURANIX_TCP_PORT:-7861}
PROFILE=${OURANIX_PROFILE:-progressive}

if [ ! -x "$SCRIPT_DIR/ouranix" ]; then
    echo "Missing executable: $SCRIPT_DIR/ouranix (try chmod +x)" >&2
    exit 1
fi

# Rust owns the final URLs and browser launch after parsing overrides and binding.
exec "$SCRIPT_DIR/ouranix" serve --open-browser --port "$PORT" --tcp-port "$TCP_PORT" --profile "$PROFILE" "$@"
