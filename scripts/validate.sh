#!/usr/bin/env bash
# Compatibility wrapper: scripts/validate.sh -> scripts/validation/validate.sh
set -euo pipefail
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
exec "$SCRIPT_DIR/validation/validate.sh" "$@"
