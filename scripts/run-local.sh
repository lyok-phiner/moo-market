#!/usr/bin/env bash
set -euo pipefail
config=${1:-config/moo.toml}
[[ -f "$config" ]] || { echo "config not found: $config" >&2; exit 2; }
export MOO_CONFIG_PATH="$(realpath "$config")"
socket=$(awk -F'=' '/^[[:space:]]*ipc_socket_path[[:space:]]*=/{gsub(/[ "\r]/,"",$2); print $2; exit}' "$config")
group=$(awk -F'=' '/^[[:space:]]*watchlist_group[[:space:]]*=/{gsub(/[ "\r]/,"",$2); print $2; exit}' "$config")
[[ -n "$socket" ]] || socket=/tmp/moo.sock
[[ -n "$group" ]] || { echo "[daemon].watchlist_group is required for local write mode" >&2; exit 2; }
if [[ -S "$socket" ]] && timeout 1 bash -c "exec 3<>/dev/null" 2>/dev/null; then
  echo "socket already exists: $socket; stop the active daemon first" >&2
  exit 3
fi
rm -f "$socket"
target/debug/moo-daemon > /tmp/moo-daemon.log 2>&1 &
daemon_pid=$!
trap 'kill "$daemon_pid" 2>/dev/null || true' EXIT
for _ in {1..100}; do [[ -S "$socket" ]] && break; sleep .1; done
[[ -S "$socket" ]] || { cat /tmp/moo-daemon.log >&2; exit 4; }
commit=$(git rev-parse HEAD)
echo "daemon_pid=$daemon_pid build_commit=$commit socket=$socket group=$group"
target/debug/moo-tui --socket "$socket"
