#!/usr/bin/env bash
# Connect moo-tui to an already-running daemon. This script never starts or stops it.
set -euo pipefail

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$root"
socket=${MOO_IPC_SOCKET_PATH:-/tmp/moo.sock}

if ! target/debug/moo-tui --socket "$socket" --probe >/dev/null 2>&1; then
  cat >&2 <<EOF
moo-tui cannot reach moo-daemon at $socket.
Start the daemon separately: scripts/start-daemon.sh
Then retry: scripts/start-tui.sh
EOF
  exit 3
fi
exec cargo run -p moo-tui-core --bin moo-tui -- --socket "$socket" "$@"
