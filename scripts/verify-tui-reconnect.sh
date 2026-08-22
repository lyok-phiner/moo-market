#!/usr/bin/env bash
set -euo pipefail
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd); cd "$ROOT"
GROUP=RustTest; CYCLES=20; FRESH=0
while [[ $# -gt 0 ]]; do case "$1" in --group) GROUP=${2:?}; shift 2;; --cycles) CYCLES=${2:?}; shift 2;; --fresh) FRESH=1; shift;; *) echo "usage: $0 [--group NAME] [--cycles N] [--fresh]" >&2; exit 2;; esac; done
STAMP=$(date +%Y%m%d-%H%M%S); ARTIFACT="${MOO_VERIFY_ARTIFACT_ROOT:-/tmp}/moo-reconnect-$STAMP"; mkdir -p "$ARTIFACT"
cargo build -p moo-tui-core --bin moo-tui -p moo-daemon-core --bin moo-daemon >/dev/null
printf 'group=%s\ncycles=%s\nfresh=%s\ncommit=%s\nstart=%s\n' "$GROUP" "$CYCLES" "$FRESH" "$(git rev-parse HEAD)" "$(date -Is)" > "$ARTIFACT/metadata.txt"
DPID=""; SOCKET=""; DAEMON_LOG=""
stop_daemon(){ set +e; [[ -n "$DPID" ]] && kill -TERM "$DPID" 2>/dev/null; [[ -n "$DPID" ]] && wait "$DPID" 2>/dev/null; DPID=""; }
start_daemon(){
  local stamp="$1"; SOCKET="/tmp/moo-reconnect-$stamp.sock"; local runtime="/tmp/moo-reconnect-runtime-$stamp"; DAEMON_LOG="$ARTIFACT/daemon-$stamp.log"
  MOO_IPC_SOCKET_PATH="$SOCKET" MOO_DAEMON_RUNTIME_DIR="$runtime" MOO_DAEMON_LOG_PATH="$DAEMON_LOG" RUST_LOG=info target/debug/moo-daemon start --foreground --socket "$SOCKET" --runtime-dir "$runtime" --log-path "$DAEMON_LOG" >"$ARTIFACT/daemon-launch-$stamp.log" 2>&1 & DPID=$!
  for _ in $(seq 1 120); do [[ -S "$SOCKET" ]] && return; sleep .1; done
  echo "DAEMON_NOT_READY stamp=$stamp" >&2; return 1
}
cleanup(){ stop_daemon; }; trap cleanup EXIT INT TERM
PASS=0
for i in $(seq 1 "$CYCLES"); do
  stamp="${STAMP}-$(printf '%02d' "$i")"; [[ "$FRESH" == 1 ]] && { stop_daemon; start_daemon "$stamp"; }
  [[ -n "$DPID" ]] || start_daemon "$STAMP"
  LOG="$ARTIFACT/cycle-$(printf '%02d' "$i")-tui.log"; START=$(date +%s%3N)
  TERM=xterm-256color MOO_IPC_SOCKET_PATH="$SOCKET" MOO_TRACE_RENDER=1 RUST_LOG=info script -qefc "stty rows 48 cols 160; target/debug/moo-tui --socket '$SOCKET' --group '$GROUP'" "$LOG" >/dev/null 2>&1 & WRAPPER_PID=$!
  TPID=$(pgrep -P "$WRAPPER_PID" -f 'moo-tui' | head -1 || true); DEADLINE=$((SECONDS + 30)); candle=""; rs=""; etf=FAIL
  while (( SECONDS < DEADLINE )); do
    candle=$(grep 'CANDLE_RENDER' "$LOG" | grep 'visible=true' | tail -1 || true)
    rs=$(grep 'RS_RENDER' "$LOG" | grep 'visible=true' | tail -1 || true)
    etf=$(grep -q 'group="ETF"' "$LOG" && echo PASS || echo FAIL)
    [[ -n "$candle" && -n "$rs" && "$etf" == PASS ]] && break
    [[ -n "$TPID" ]] && kill -0 "$TPID" 2>/dev/null || true; sleep 1
  done
  if [[ -z "$candle" || -z "$rs" || "$etf" != PASS ]]; then
    printf 'HARNESS_DEADLINE_REACHED cycle=%02d elapsed_ms=%s wrapper_pid=%s tui_pid=%s daemon_pid=%s\n' "$i" "$(( $(date +%s%3N)-START ))" "$WRAPPER_PID" "$TPID" "$DPID" >> "$ARTIFACT/cycle-$(printf '%02d' "$i")-diag.txt"
    ps -eo pid,ppid,pgid,sid,stat,wchan,cmd | grep -E "($WRAPPER_PID|${TPID:-^$}|$DPID)" > "$ARTIFACT/cycle-$(printf '%02d' "$i")-process-tree.txt" || true
    [[ -n "$TPID" ]] && { cat "/proc/$TPID/status" > "$ARTIFACT/cycle-$(printf '%02d' "$i")-tui-status.txt" 2>&1 || true; cat "/proc/$TPID/wchan" > "$ARTIFACT/cycle-$(printf '%02d' "$i")-tui-wchan.txt" 2>&1 || true; ls "/proc/$TPID/task" > "$ARTIFACT/cycle-$(printf '%02d' "$i")-tui-tasks.txt" 2>&1 || true; ls -l "/proc/$TPID/fd" > "$ARTIFACT/cycle-$(printf '%02d' "$i")-tui-fds.txt" 2>&1 || true; }
  fi
  [[ -n "$TPID" ]] && kill -TERM "$TPID" 2>/dev/null || true; kill -TERM "$WRAPPER_PID" 2>/dev/null || true; wait "$WRAPPER_PID" 2>/dev/null || true
  # Session cleanup / leak check: wait for the daemon to observe session end
  # and active session count to return to 0.
  DAEMON_SESS_LOG="$ARTIFACT/daemon-launch-$STAMP.log"
  [[ -f "$DAEMON_SESS_LOG" ]] || DAEMON_SESS_LOG=$(ls -t "$ARTIFACT"/daemon-launch-*.log 2>/dev/null | head -1 || true)
  session_cleanup=FAIL
  for _ in $(seq 1 50); do
    if grep -q "TUI_SESSION_END.*active_sessions=0" "$DAEMON_SESS_LOG" 2>/dev/null; then session_cleanup=PASS; break; fi
    sleep .1
  done
  generation=$(grep -m1 "TUI_SESSION_START" "$DAEMON_SESS_LOG" | sed -n 's/.*generation=\([0-9]*\).*/\1/p')
  [[ -n "$candle" ]] && c=PASS || c=FAIL; [[ -n "$rs" ]] && r=PASS || r=FAIL
  if [[ "$c" == PASS && "$r" == PASS && "$etf" == PASS && "$session_cleanup" == PASS ]]; then result=PASS; PASS=$((PASS+1)); else result=FAIL; fi
  elapsed=$(( $(date +%s%3N)-START ))
  printf 'cycle=%02d generation=%s candle_render=%s rs_render=%s etf_loading_exit=%s session_cleanup=%s result=%s elapsed_ms=%s daemon_pid=%s\n' "$i" "${generation:-?}" "$c" "$r" "$etf" "$session_cleanup" "$result" "$elapsed" "$DPID" | tee -a "$ARTIFACT/summary.txt"
  if [[ "$result" != PASS ]]; then
    printf 'SESSION_DIAG_DUMP cycle=%02d elapsed_ms=%s candle=%s rs=%s etf=%s socket=%s daemon_pid=%s tui_pid=%s\n' "$i" "$elapsed" "$c" "$r" "$etf" "$SOCKET" "$DPID" "$TPID" > "$ARTIFACT/cycle-$(printf '%02d' "$i")-diag.txt"
    ps -o pid,ppid,stat,wchan,cmd -p "$TPID","$DPID" >> "$ARTIFACT/cycle-$(printf '%02d' "$i")-diag.txt" 2>&1 || true
    grep -E 'RS_BATCH|CANDLE|RS_RENDER|CANDLE_RENDER|group="ETF"|TUI_SESSION|REQ_|EVENT_|STATE_' "$LOG" > "$ARTIFACT/cycle-$(printf '%02d' "$i")-diag-events.txt" || true
    grep -E 'high frequency|RateLimited|rate limit|backend|request failed' "$DAEMON_LOG" > "$ARTIFACT/cycle-$(printf '%02d' "$i")-daemon-failure.txt" || true
  fi
  [[ "$FRESH" == 1 ]] && stop_daemon
  [[ "$result" == PASS ]] || { echo "failed_cycle=$i" >> "$ARTIFACT/summary.txt"; break; }
done
[[ "$FRESH" == 1 ]] && stop_daemon
printf 'pass=%s fail=%s end=%s\n' "$PASS" "$((CYCLES-PASS))" "$(date -Is)" >> "$ARTIFACT/summary.txt"; printf 'artifact=%s\n' "$ARTIFACT"; [[ "$PASS" -eq "$CYCLES" ]]
