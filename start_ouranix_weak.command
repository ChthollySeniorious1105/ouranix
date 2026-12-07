#!/bin/sh
set -eu
SCRIPT_DIR=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
export OURANIX_PROFILE=weak
exec "$SCRIPT_DIR/start_ouranix.sh" "$@"
