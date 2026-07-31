#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
CODE_DIR="$(cd "$SCRIPT_DIR/../.." && pwd)"
STRICT=0
CHECK_LOG_LINES="${MOO_DEV_DIAG_LOG_LINES:-40}"
ISSUES=0
WARNINGS=0

log() { printf '%s\n' "$*"; }
warn() { printf 'WARNING: %s\n' "$*" >&2; WARNINGS=$((WARNINGS + 1)); }
issue() { printf 'ISSUE: %s\n' "$*" >&2; ISSUES=$((ISSUES + 1)); }
fail() { printf 'ERROR: %s\n' "$*" >&2; exit 2; }

usage() {
    cat <<'USAGE'
Usage: scripts/diagnose-runtime.sh [--strict] [--help]

Inspect local moo developer runtime health without starting or stopping services.

Checks:
  - repository and git status
  - required local tools
  - relevant MOO_* / RUST_LOG environment
  - OpenD TCP reachability
  - moo-daemon and moo-tui binaries
  - IPC socket path state and optional read-only TUI probe
  - developer daemon PID file ownership hints
  - developer daemon log tail

Options:
  --strict    exit non-zero when issues or warnings are found
  --help      show this help

Environment:
  MOO_OPEND_HOST                 OpenD host (default: 127.0.0.1)
  MOO_OPEND_PORT                 OpenD port (default: 11111)
  MOO_IPC_SOCKET_PATH            IPC socket (default: /tmp/moo-dev.sock)
  MOO_SUBSCRIPTION_STATE_PATH    state file (default: /tmp/moo-dev-subscriptions.json)
  MOO_DEV_DAEMON_LOG             daemon log (default: /tmp/moo-dev-daemon.log)
  MOO_DEV_DAEMON_PID_FILE        script-owned PID file (default: /tmp/moo-dev-daemon.pid)
  MOO_DEV_DAEMON_BIN             daemon binary override
  MOO_DEV_TUI_BIN                TUI binary override
  MOO_DEV_DIAG_LOG_LINES         daemon log tail lines (default: 40)
USAGE
}

parse_args() {
    while [ "$#" -gt 0 ]; do
        case "$1" in
            --strict) STRICT=1 ;;
            --help) usage; exit 0 ;;
            *) fail "unknown argument: $1" ;;
        esac
        shift
    done
}

init_env() {
    export MOO_OPEND_HOST="${MOO_OPEND_HOST:-127.0.0.1}"
    export MOO_OPEND_PORT="${MOO_OPEND_PORT:-11111}"
    export MOO_IPC_SOCKET_PATH="${MOO_IPC_SOCKET_PATH:-/tmp/moo-dev.sock}"
    export MOO_SUBSCRIPTION_STATE_PATH="${MOO_SUBSCRIPTION_STATE_PATH:-/tmp/moo-dev-subscriptions.json}"
    export MOO_DEV_DAEMON_LOG="${MOO_DEV_DAEMON_LOG:-/tmp/moo-dev-daemon.log}"
    export MOO_DEV_DAEMON_PID_FILE="${MOO_DEV_DAEMON_PID_FILE:-/tmp/moo-dev-daemon.pid}"
    DAEMON_BIN="${MOO_DEV_DAEMON_BIN:-$CODE_DIR/target/debug/moo-daemon}"
    TUI_BIN="${MOO_DEV_TUI_BIN:-$CODE_DIR/target/debug/moo-tui}"
}

require_command_check() {
    local cmd="$1"
    if [ "${MOO_DEV_TEST_MISSING_COMMAND:-}" = "$cmd" ]; then
        issue "required command '$cmd' not found in PATH"
        return 1
    fi
    if command -v "$cmd" >/dev/null 2>&1; then
        log "  ok: $cmd ($(command -v "$cmd"))"
        return 0
    fi
    issue "required command '$cmd' not found in PATH"
    return 1
}

is_socket_path() { [ -S "$1" ]; }

is_numeric_pid() {
    case "$1" in
        ''|*[!0-9]*) return 1 ;;
        *) return 0 ;;
    esac
}

pid_alive() {
    local pid="$1"
    is_numeric_pid "$pid" && kill -0 "$pid" >/dev/null 2>&1
}

check_repo() {
    log "== repository =="
    log "  code_dir: $CODE_DIR"
    if [ -f "$CODE_DIR/Cargo.toml" ]; then
        log "  ok: Cargo.toml found"
    else
        issue "Cargo.toml not found under $CODE_DIR"
    fi
    if command -v git >/dev/null 2>&1; then
        local head status
        head="$(cd "$CODE_DIR" && git rev-parse --short HEAD 2>/dev/null || true)"
        [ -n "$head" ] && log "  head: $head"
        if [ -n "${MOO_DEV_TEST_GIT_STATUS:-}" ]; then
            status="$MOO_DEV_TEST_GIT_STATUS"
        else
            status="$(cd "$CODE_DIR" && git status --short 2>/dev/null || true)"
        fi
        if [ -n "$status" ]; then
            warn "git working tree is dirty"
            printf '%s\n' "$status" >&2
        else
            log "  ok: git working tree clean"
        fi
    else
        warn "git not available; repository status skipped"
    fi
}

check_tools() {
    log "== tools =="
    require_command_check bash || true
    require_command_check cargo || true
    require_command_check rustc || true
    require_command_check timeout || true
    require_command_check kill || true
    require_command_check sleep || true
    require_command_check test || true
}

print_env_value() {
    local name="$1"
    local value="${!name-}"
    if [ -n "$value" ]; then
        log "  $name=$value"
    else
        log "  $name=<unset>"
    fi
}

check_environment() {
    log "== environment =="
    print_env_value MOO_OPEND_HOST
    print_env_value MOO_OPEND_PORT
    print_env_value MOO_CONNECT_TIMEOUT_MS
    print_env_value MOO_REQUEST_TIMEOUT_MS
    print_env_value MOO_IPC_SOCKET_PATH
    print_env_value MOO_SUBSCRIPTION_STATE_PATH
    print_env_value MOO_LOG_LEVEL
    print_env_value RUST_LOG
    print_env_value MOO_DEV_DAEMON_LOG
    print_env_value MOO_DEV_DAEMON_PID_FILE
    log "  daemon_bin=$DAEMON_BIN"
    log "  tui_bin=$TUI_BIN"
}

check_opend() {
    log "== OpenD TCP =="
    log "  endpoint: $MOO_OPEND_HOST:$MOO_OPEND_PORT"
    if [ "${MOO_DEV_TEST_OPEND_REACHABLE:-}" = "1" ]; then
        log "  ok: reachable (test override)"
        return 0
    fi
    if [ "${MOO_DEV_TEST_OPEND_REACHABLE:-}" = "0" ]; then
        issue "OpenD TCP check failed for $MOO_OPEND_HOST:$MOO_OPEND_PORT (test override)"
        return 1
    fi
    if timeout 2 bash -c "</dev/tcp/$MOO_OPEND_HOST/$MOO_OPEND_PORT" >/dev/null 2>&1; then
        log "  ok: TCP reachable"
    else
        issue "OpenD TCP check failed for $MOO_OPEND_HOST:$MOO_OPEND_PORT"
    fi
}

check_binaries() {
    log "== binaries =="
    if [ -x "$DAEMON_BIN" ]; then
        log "  ok: daemon executable $DAEMON_BIN"
    elif [ -e "$DAEMON_BIN" ]; then
        issue "daemon binary exists but is not executable: $DAEMON_BIN"
    else
        issue "daemon binary missing: $DAEMON_BIN (run cargo build --bin moo-daemon --bin moo-tui)"
    fi
    if [ -x "$TUI_BIN" ]; then
        log "  ok: TUI executable $TUI_BIN"
    elif [ -e "$TUI_BIN" ]; then
        issue "TUI binary exists but is not executable: $TUI_BIN"
    else
        issue "TUI binary missing: $TUI_BIN (run cargo build --bin moo-daemon --bin moo-tui)"
    fi
}

status_probe() {
    if [ -n "${MOO_DEV_TEST_READY_FILE:-}" ]; then
        [ -f "$MOO_DEV_TEST_READY_FILE" ]
        return $?
    fi
    [ -x "$TUI_BIN" ] || return 1
    timeout 5 "$TUI_BIN" --socket "$MOO_IPC_SOCKET_PATH" --all >/dev/null 2>&1
}

check_socket() {
    log "== IPC socket =="
    log "  path: $MOO_IPC_SOCKET_PATH"
    if [ ! -e "$MOO_IPC_SOCKET_PATH" ]; then
        warn "IPC socket path does not exist; daemon is likely not running"
        return 0
    fi
    if is_socket_path "$MOO_IPC_SOCKET_PATH"; then
        log "  ok: Unix socket exists"
        if status_probe; then
            log "  ok: read-only TUI probe succeeded"
        else
            issue "Unix socket exists but read-only TUI probe failed"
        fi
        return 0
    fi
    issue "IPC path exists but is not a Unix socket; do not delete automatically: $MOO_IPC_SOCKET_PATH"
}

check_pid_file() {
    log "== daemon PID file =="
    log "  path: $MOO_DEV_DAEMON_PID_FILE"
    if [ ! -e "$MOO_DEV_DAEMON_PID_FILE" ]; then
        log "  info: PID file absent"
        return 0
    fi
    if [ ! -f "$MOO_DEV_DAEMON_PID_FILE" ]; then
        issue "PID path exists but is not a regular file: $MOO_DEV_DAEMON_PID_FILE"
        return 0
    fi
    local pid
    pid="$(cat "$MOO_DEV_DAEMON_PID_FILE" 2>/dev/null || true)"
    log "  recorded_pid: $pid"
    if ! is_numeric_pid "$pid"; then
        issue "PID file contains a non-numeric PID"
        return 0
    fi
    if pid_alive "$pid"; then
        log "  ok: recorded PID is alive"
    else
        warn "PID file is stale; recorded PID is not alive"
    fi
}

check_log() {
    log "== daemon log =="
    log "  path: $MOO_DEV_DAEMON_LOG"
    if [ ! -e "$MOO_DEV_DAEMON_LOG" ]; then
        warn "daemon log does not exist"
        return 0
    fi
    if [ ! -f "$MOO_DEV_DAEMON_LOG" ]; then
        issue "daemon log path exists but is not a regular file: $MOO_DEV_DAEMON_LOG"
        return 0
    fi
    local bytes
    bytes="$(wc -c < "$MOO_DEV_DAEMON_LOG" | tr -d ' ')"
    log "  size_bytes: $bytes"
    log "  tail_lines: $CHECK_LOG_LINES"
    tail -n "$CHECK_LOG_LINES" "$MOO_DEV_DAEMON_LOG" | sed 's/^/  | /'
}

print_summary() {
    log "== summary =="
    log "  issues: $ISSUES"
    log "  warnings: $WARNINGS"
    if [ "$ISSUES" -eq 0 ] && [ "$WARNINGS" -eq 0 ]; then
        log "  health: ok"
    elif [ "$ISSUES" -eq 0 ]; then
        log "  health: warnings"
    else
        log "  health: issues"
    fi
}

main() {
    parse_args "$@"
    init_env
    check_repo
    check_tools
    check_environment
    check_opend || true
    check_binaries
    check_socket
    check_pid_file
    check_log
    print_summary
    if [ "$STRICT" -eq 1 ] && { [ "$ISSUES" -gt 0 ] || [ "$WARNINGS" -gt 0 ]; }; then
        exit 1
    fi
}

main "$@"
