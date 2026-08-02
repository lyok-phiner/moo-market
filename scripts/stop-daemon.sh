#!/usr/bin/env bash
# Explicit daemon shutdown. TUI exit never invokes this command.
set -euo pipefail

socket=${MOO_IPC_SOCKET_PATH:-/tmp/moo.sock}
pid_file="${MOO_DAEMON_PID_PATH:-${socket}.pid}"
[[ -f "$pid_file" ]] || { echo "no managed daemon PID file at $pid_file" >&2; exit 3; }
pid=$(cat "$pid_file")
[[ "$pid" =~ ^[0-9]+$ ]] && kill -0 "$pid" 2>/dev/null || {
  echo "daemon PID file is stale: $pid_file" >&2
  rm -f "$pid_file"
  exit 4
}
kill -TERM "$pid"
for _ in {1..100}; do
  kill -0 "$pid" 2>/dev/null || { rm -f "$pid_file"; echo "moo-daemon stopped pid=$pid"; exit 0; }
  sleep 0.1
done
echo "moo-daemon did not stop within 10 seconds: pid=$pid" >&2
exit 5
