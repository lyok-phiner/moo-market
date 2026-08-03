#!/usr/bin/env bash
# Start moo-daemon as a background service (default) or foreground with
# --foreground. Thin wrapper: all lifecycle logic lives in the daemon binary.
set -euo pipefail

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$root"
exec cargo run -p moo-daemon-core --bin moo-daemon -- start "$@"
