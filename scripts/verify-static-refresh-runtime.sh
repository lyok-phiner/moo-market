#!/usr/bin/env bash
set -euo pipefail
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd); cd "$ROOT"
STAMP=$(date +%Y%m%d-%H%M%S); ART="/tmp/moo-refresh-$STAMP"; mkdir -p "$ART"
cargo build -p moo-daemon-core --bin moo-daemon -p moo-tui-core --bin moo-tui >/dev/null 2>&1 && cargo build -p moo --example refresh_static_metadata >/dev/null 2>&1
SOCKET="$ART/refresh.sock"; RUNTIME="$ART/runtime"; DLOG="$ART/daemon.log"
MOO_IPC_SOCKET_PATH="$SOCKET" MOO_DAEMON_RUNTIME_DIR="$RUNTIME" MOO_DAEMON_LOG_PATH="$DLOG" RUST_LOG=info \
  target/debug/moo-daemon start --foreground --socket "$SOCKET" --runtime-dir "$RUNTIME" --log-path "$DLOG" >"$ART/launch.log" 2>&1 & DPID=$!
for _ in $(seq 1 150); do [[ -S "$SOCKET" ]] && break; sleep .1; done
[[ -S "$SOCKET" ]] || { echo "DAEMON_NOT_READY"; tail -20 "$ART/launch.log"; kill -9 "$DPID" 2>/dev/null; exit 1; }
sleep 2

REV_BEFORE=$(grep -oE 'STATIC_REPO_READY revision=[0-9]+' "$DLOG" | tail -1 || true)
MOO_IPC_SOCKET_PATH="$SOCKET" target/debug/examples/refresh_static_metadata > "$ART/probe1.txt" 2>&1 || true
sleep 1
grep -c 'STATIC_REFRESH_SUCCESS' "$DLOG" > "$ART/success-count.txt" || true
grep -c 'STATIC_REFRESH_RATE_LIMITED' "$DLOG" > "$ART/rate-count.txt" || true
grep -oE 'STATIC_REFRESH_SUCCESS revision=[0-9]+' "$DLOG" | tail -1 > "$ART/after-rev.txt" || true

# One TUI reconnect after refresh to prove refreshed cache is replayable.
TERM=xterm-256color MOO_IPC_SOCKET_PATH="$SOCKET" MOO_TRACE_RENDER=1 RUST_LOG=info script -qefc "stty rows 48 cols 160; target/debug/moo-tui --socket '$SOCKET' --group 'RustTest'" "$ART/tui.log" >/dev/null 2>&1 & W=$!
TPID=$(pgrep -P "$W" -f moo-tui | head -1 || true)
for _ in $(seq 1 60); do grep -q 'CANDLE_RENDER.*visible=true' "$ART/tui.log" && break; sleep .5; done
[[ -n "$TPID" ]] && kill -TERM "$TPID" 2>/dev/null || true; kill -TERM "$W" 2>/dev/null || true; wait "$W" 2>/dev/null || true
TUI_CANDLE=$(grep -c 'CANDLE_RENDER.*visible=true' "$ART/tui.log" || true)
TUI_RS=$(grep -c 'RS_RENDER.*visible=true' "$ART/tui.log" || true)

kill -TERM "$DPID" 2>/dev/null || true; wait "$DPID" 2>/dev/null || true
echo "artifact=$ART"
echo "daemon_pid=$DPID"
echo "rev_before=$REV_BEFORE"
echo "refresh_probe1:"; cat "$ART/probe1.txt"
echo "success_count=$(cat "$ART/success-count.txt") rate_limited_count=$(cat "$ART/rate-count.txt") after_rev=$(cat "$ART/after-rev.txt")"
echo "reconnect_tui: candle_ready_count=$TUI_CANDLE rs_ready_count=$TUI_RS"
