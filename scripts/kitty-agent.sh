#!/usr/bin/env bash
# Compatibility wrapper: scripts/kitty-agent.sh -> scripts/maintenance/kitty-agent.sh
set -euo pipefail
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
exec "$SCRIPT_DIR/maintenance/kitty-agent.sh" "$@"
