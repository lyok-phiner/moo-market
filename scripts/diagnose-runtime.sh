#!/usr/bin/env bash
# Compatibility wrapper: scripts/diagnose-runtime.sh -> scripts/diagnostics/diagnose-runtime.sh
set -euo pipefail
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
exec "$SCRIPT_DIR/diagnostics/diagnose-runtime.sh" "$@"
