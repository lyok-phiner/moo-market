#!/usr/bin/env bash
# Start moo-daemon independently. Default is foreground for shell/service-manager ownership.
set -euo pipefail

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$root"
socket=${MOO_IPC_SOCKET_PATH:-/tmp/moo.sock}
pid_file="${MOO_DAEMON_PID_PATH:-${socket}.pid}"
mode=${1:-}

if [[ "$mode" != "" && "$mode" != "--background" ]]; then
  echo "usage: scripts/start-daemon.sh [--background]" >&2
  exit 2
fi
if [[ -S "$socket" ]]; then
  if target/debug/moo-tui --socket "$socket" --probe >/dev/null 2>&1; then
    echo "moo-daemon is already ready at $socket; stop it explicitly first" >&2
    exit 3
  fi
fi

if [[ "$mode" != "--background" ]]; then
  exec cargo run --bin moo-daemon
fi

mkdir -p "$(dirname "$pid_file")"
rm -f "$pid_file"
nohup cargo run --bin moo-daemon >"${MOO_DAEMON_LOG_PATH:-/tmp/moo-daemon.log}" 2>&1 &
pid=$!
printf '%s\n' "$pid" >"$pid_file"
for _ in {1..100}; do
  if target/debug/moo-tui --socket "$socket" --probe >/dev/null 2>&1; then
    echo "moo-daemon ready pid=$pid socket=$socket pid_file=$pid_file"
    exit 0
  fi
  if ! kill -0 "$pid" 2>/dev/null; then
    echo "moo-daemon exited before readiness; see ${MOO_DAEMON_LOG_PATH:-/tmp/moo-daemon.log}" >&2
    rm -f "$pid_file"
    exit 4
  fi
  sleep 0.1
done
echo "moo-daemon did not become ready at $socket" >&2
exit 5
