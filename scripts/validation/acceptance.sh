#!/usr/bin/env bash
# 000S.11 acceptance mode: real OpenD / TUI / lifecycle acceptance.
#
# This mode is NEVER triggered by --full-fast, --full, or --ci. It requires a
# reachable OpenD endpoint and performs bounded real lifecycle work.
#
# By default it uses an isolated temporary runtime dir/socket/log so the
# operator's daemon is never touched. Set MOO_ACCEPTANCE_REAL=1 to use the
# operator default paths (/tmp/moo.sock, $XDG_RUNTIME_DIR/moo) instead.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$root"

bin="$root/target/debug/moo-daemon"
tui="$root/target/debug/moo-tui"

if [[ ! -x "$bin" || ! -x "$tui" ]]; then
  echo "acceptance: build required: cargo build --bin moo-daemon --bin moo-tui" >&2
  exit 2
fi

# OpenD reachability gate.
if ! (exec 3<>/dev/tcp/127.0.0.1/11111) 2>/dev/null; then
  echo "acceptance: OpenD is not reachable at 127.0.0.1:11111; cannot run real acceptance" >&2
  exit 3
fi

if [[ "${MOO_ACCEPTANCE_REAL:-0}" == "1" ]]; then
  runtime="${MOO_DAEMON_RUNTIME_DIR:-/tmp/moo-acceptance-runtime}"
  socket="${MOO_IPC_SOCKET_PATH:-/tmp/moo-acceptance.sock}"
  log="${MOO_DAEMON_LOG_PATH:-/tmp/moo-acceptance.log}"
else
  work="$(mktemp -d)"
  runtime="$work/runtime"
  socket="$work/moo.sock"
  log="$work/moo-daemon.log"
fi

export MOO_IPC_SOCKET_PATH="$socket"
export MOO_DAEMON_RUNTIME_DIR="$runtime"
export MOO_DAEMON_LOG_PATH="$log"
export MOO_DAEMON_START_TIMEOUT_MS="${MOO_DAEMON_START_TIMEOUT_MS:-30000}"
export MOO_SUBSCRIPTION_STATE_PATH="${MOO_SUBSCRIPTION_STATE_PATH:-$work/subs.json}"
export MOO_LOG_LEVEL="${MOO_LOG_LEVEL:-warn}"

fail() { echo "acceptance: FAIL: $*" >&2; exit 1; }

echo "acceptance: runtime=$runtime socket=$socket log=$log"
"$bin" stop >/dev/null 2>&1 || true

echo "acceptance: start"
"$bin" start >/dev/null 2>&1 || fail "start"
"$bin" status >/dev/null 2>&1 || fail "status after start"

echo "acceptance: tui probe"
timeout 8 "$tui" --socket "$socket" --probe >/dev/null 2>&1 || fail "tui probe"

echo "acceptance: restart"
before="$(grep -o '"pid":[0-9]*' "$runtime/moo-daemon.pid" 2>/dev/null | grep -o '[0-9]*' || true)"
"$bin" restart >/dev/null 2>&1 || fail "restart"
after="$(grep -o '"pid":[0-9]*' "$runtime/moo-daemon.pid" 2>/dev/null | grep -o '[0-9]*' || true)"
[[ -n "$after" && "$after" != "$before" ]] || fail "restart did not change pid"

echo "acceptance: duplicate rejection"
if "$bin" start >/dev/null 2>&1; then fail "duplicate start was accepted"; fi

echo "acceptance: lifecycle cycles (5)"
for i in 1 2 3 4 5; do
  "$bin" restart >/dev/null 2>&1 || fail "cycle $i restart"
  "$bin" status >/dev/null 2>&1 || fail "cycle $i status"
done

echo "acceptance: stop + cleanup"
"$bin" stop >/dev/null 2>&1 || fail "stop"
if [[ -e "$socket" ]]; then fail "socket not removed"; fi
if [[ -d "$runtime" ]] && [[ -n "$(ls -A "$runtime" 2>/dev/null)" ]]; then fail "runtime state not cleaned"; fi

echo "acceptance: PASS"
