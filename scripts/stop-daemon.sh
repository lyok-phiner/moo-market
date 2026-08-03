#!/usr/bin/env bash
# Stop the moo-daemon background service. Thin wrapper: PID/lock/socket safety
# and graceful shutdown are owned by the daemon binary.
set -euo pipefail

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$root"
exec cargo run -p moo-daemon-core --bin moo-daemon -- stop "$@"
