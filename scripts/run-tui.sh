#!/usr/bin/env bash
# Compatibility wrapper: scripts/run-tui.sh -> scripts/run/run-tui.sh
set -euo pipefail
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
exec "$SCRIPT_DIR/run/run-tui.sh" "$@"
