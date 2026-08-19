#!/usr/bin/env bash
set -euo pipefail

ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$ROOT"
GROUP=""
DURATION=240
SYMBOL=""
while [[ $# -gt 0 ]]; do
  case "$1" in
    --group) GROUP=${2:?--group requires a value}; shift 2 ;;
    --duration) DURATION=${2:?--duration requires a value}; shift 2 ;;
    --symbol) SYMBOL=${2:?--symbol requires a value}; shift 2 ;;
    --help) echo "usage: scripts/verify-live-candles.sh --group GROUP [--duration SECONDS] [--symbol SYMBOL]"; exit 0 ;;
    *) echo "unknown argument: $1" >&2; exit 2 ;;
  esac
done
[[ -n "$GROUP" ]] || { echo "--group is required" >&2; exit 2; }
[[ "$DURATION" =~ ^[0-9]+$ ]] || { echo "--duration must be numeric" >&2; exit 2; }

STAMP=$(date +%Y%m%d-%H%M%S)
ARTIFACT="${MOO_VERIFY_ARTIFACT_ROOT:-/tmp}/moo-candle-verify-$STAMP"
mkdir -p "$ARTIFACT"
DAEMON_LOG="$ARTIFACT/daemon.log"
TUI_LOG="$ARTIFACT/tui.log"
META="$ARTIFACT/metadata.txt"
FILTERED="$ARTIFACT/candle.filtered.log"
SUMMARY="$ARTIFACT/summary.txt"
SOCKET="${MOO_IPC_SOCKET_PATH:-/tmp/moo-verify-$STAMP.sock}"
RUNTIME_DIR="${MOO_DAEMON_RUNTIME_DIR:-/tmp/moo-verify-runtime-$STAMP}"
PID_FILE="$RUNTIME_DIR/moo-daemon.pid"
DAEMON_LOG_REAL="$ARTIFACT/daemon-runtime.log"

cleanup() {
  set +e
  if [[ -n "${TUI_PID:-}" ]] && kill -0 "$TUI_PID" 2>/dev/null; then kill -TERM "$TUI_PID" 2>/dev/null; wait "$TUI_PID" 2>/dev/null; fi
  if [[ -n "${DAEMON_PID:-}" ]] && kill -0 "$DAEMON_PID" 2>/dev/null; then kill -TERM "$DAEMON_PID" 2>/dev/null; wait "$DAEMON_PID" 2>/dev/null; fi
}
trap cleanup EXIT INT TERM

printf 'group=%s\nduration=%s\nsocket=%s\nruntime_dir=%s\ncommit=%s\nstart=%s\n' \
  "$GROUP" "$DURATION" "$SOCKET" "$RUNTIME_DIR" "$(git rev-parse HEAD)" "$(date -Is)" > "$META"

# Own an isolated foreground daemon so verification variables and log sink are certain.
MOO_DAEMON_RUNTIME_DIR="$RUNTIME_DIR" MOO_IPC_SOCKET_PATH="$SOCKET" \
MOO_DAEMON_LOG_PATH="$DAEMON_LOG_REAL" MOO_VERIFY_CANDLES=1 MOO_TRACE_CANDLES=1 RUST_LOG=info \
cargo run -p moo-daemon-core --bin moo-daemon -- start --foreground --socket "$SOCKET" --runtime-dir "$RUNTIME_DIR" --log-path "$DAEMON_LOG_REAL" >"$DAEMON_LOG" 2>&1 &
DAEMON_PID=$!
for _ in $(seq 1 80); do [[ -S "$SOCKET" ]] && break; sleep 0.25; done
[[ -S "$SOCKET" ]] || { echo "daemon did not become ready; see $DAEMON_LOG" >&2; exit 1; }

MOO_IPC_SOCKET_PATH="$SOCKET" MOO_VERIFY_CANDLES=1 MOO_TRACE_CANDLES=1 MOO_TRACE_LIVE=1 RUST_LOG=info \
cargo run -p moo-tui-core --bin moo-tui -- --socket "$SOCKET" --group "$GROUP" >"$TUI_LOG" 2>&1 &
TUI_PID=$!
END=$((SECONDS + DURATION))
while (( SECONDS < END )); do kill -0 "$TUI_PID" 2>/dev/null || break; sleep 1; done
kill -TERM "$TUI_PID" 2>/dev/null || true
wait "$TUI_PID" 2>/dev/null || true
printf 'end=%s\ndaemon_pid=%s\ntui_pid=%s\n' "$(date -Is)" "$DAEMON_PID" "$TUI_PID" >> "$META"

cat "$DAEMON_LOG" "$DAEMON_LOG_REAL" "$TUI_LOG" 2>/dev/null | grep -E 'candle\.verify|candle\.runtime|live\.runtime' > "$FILTERED" || true
python3 "$ROOT/scripts/verify-live-candles.py" "$DAEMON_LOG_REAL" "$TUI_LOG" "$SYMBOL" > "$SUMMARY" 2>&1 || true
printf 'artifact=%s\n' "$ARTIFACT"
cat "$SUMMARY"
