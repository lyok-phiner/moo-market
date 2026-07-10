#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
CODE_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"

DAEMON_STARTED=0
DAEMON_PID=""
REUSED_DAEMON=0
KEEP_DAEMON="${MOO_DEV_KEEP_DAEMON:-0}"
SKIP_BUILD="${MOO_DEV_SKIP_BUILD:-0}"
REQUIRE_CLEAN_GIT="${MOO_DEV_REQUIRE_CLEAN_GIT:-0}"

log() { printf '%s\n' "$*"; }
warn() { printf 'WARNING: %s\n' "$*" >&2; }
fail() { printf 'ERROR: %s\n' "$*" >&2; exit 1; }

usage() {
    cat <<'USAGE'
Usage: scripts/run-tui.sh [--skip-build] [--require-clean] [--keep-daemon] [--help]

Developer launcher for moo-daemon + moo-tui.

Environment:
  MOO_OPEND_HOST                 OpenD host (default: 127.0.0.1)
  MOO_OPEND_PORT                 OpenD port (default: 11111)
  MOO_CONNECT_TIMEOUT_MS         daemon OpenD connect timeout
  MOO_REQUEST_TIMEOUT_MS         daemon OpenD request timeout
  MOO_IPC_SOCKET_PATH            IPC socket (default: /tmp/moo-dev.sock)
  MOO_SUBSCRIPTION_STATE_PATH    state file (default: /tmp/moo-dev-subscriptions.json)
  MOO_LOG_LEVEL / RUST_LOG       daemon logging
  MOO_DEV_DAEMON_LOG             daemon log (default: /tmp/moo-dev-daemon.log)
  MOO_DEV_DAEMON_PID_FILE        script-owned PID file (default: /tmp/moo-dev-daemon.pid)
  MOO_DEV_SKIP_BUILD=1           skip cargo build; require executable binaries
  MOO_DEV_REQUIRE_CLEAN_GIT=1    fail on dirty git status before startup
  MOO_DEV_KEEP_DAEMON=1          keep a daemon started by this script
USAGE
}

parse_args() {
    while [ "$#" -gt 0 ]; do
        case "$1" in
            --skip-build) SKIP_BUILD=1 ;;
            --require-clean) REQUIRE_CLEAN_GIT=1 ;;
            --keep-daemon) KEEP_DAEMON=1 ;;
            --help) usage; exit 0 ;;
            *) fail "unknown argument: $1" ;;
        esac
        shift
    done
}

require_command() {
    local cmd="$1"
    if [ "${MOO_DEV_TEST_MISSING_COMMAND:-}" = "$cmd" ]; then
        fail "required command '$cmd' not found in PATH"
    fi
    command -v "$cmd" >/dev/null 2>&1 || fail "required command '$cmd' not found in PATH"
}

is_socket_path() {
    [ -S "$1" ]
}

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

cleanup() {
    local status=$?
    if [ "$DAEMON_STARTED" -eq 1 ] && [ "$KEEP_DAEMON" != "1" ] && [ -n "$DAEMON_PID" ]; then
        log "[cleanup] stopping script-owned daemon pid=$DAEMON_PID"
        if pid_alive "$DAEMON_PID"; then
            kill "$DAEMON_PID" >/dev/null 2>&1 || true
            local i=0
            while pid_alive "$DAEMON_PID" && [ "$i" -lt 25 ]; do
                sleep 0.2
                i=$((i + 1))
            done
            if pid_alive "$DAEMON_PID"; then
                warn "script-owned daemon pid=$DAEMON_PID did not exit after SIGTERM"
            fi
        fi
        if [ -f "$MOO_DEV_DAEMON_PID_FILE" ]; then
            local recorded
            recorded="$(cat "$MOO_DEV_DAEMON_PID_FILE" 2>/dev/null || true)"
            if [ "$recorded" = "$DAEMON_PID" ]; then
                rm -f "$MOO_DEV_DAEMON_PID_FILE"
            fi
        fi
        if is_socket_path "$MOO_IPC_SOCKET_PATH"; then
            rm -f "$MOO_IPC_SOCKET_PATH"
        fi
        log "[cleanup] daemon log retained at $MOO_DEV_DAEMON_LOG"
    elif [ "$REUSED_DAEMON" -eq 1 ]; then
        log "[cleanup] reused daemon preserved"
    fi
    exit "$status"
}

init_env() {
    export MOO_OPEND_HOST="${MOO_OPEND_HOST:-127.0.0.1}"
    export MOO_OPEND_PORT="${MOO_OPEND_PORT:-11111}"
    export MOO_IPC_SOCKET_PATH="${MOO_IPC_SOCKET_PATH:-/tmp/moo-dev.sock}"
    export MOO_SUBSCRIPTION_STATE_PATH="${MOO_SUBSCRIPTION_STATE_PATH:-/tmp/moo-dev-subscriptions.json}"
    export MOO_DEV_DAEMON_LOG="${MOO_DEV_DAEMON_LOG:-/tmp/moo-dev-daemon.log}"
    export MOO_DEV_DAEMON_PID_FILE="${MOO_DEV_DAEMON_PID_FILE:-/tmp/moo-dev-daemon.pid}"
    export MOO_LOG_LEVEL="${MOO_LOG_LEVEL:-info}"
    DAEMON_BIN="${MOO_DEV_DAEMON_BIN:-$CODE_DIR/target/debug/moo-daemon}"
    TUI_BIN="${MOO_DEV_TUI_BIN:-$CODE_DIR/target/debug/moo-tui}"
}

check_repo() {
    log "[check] repository $CODE_DIR"
    [ -f "$CODE_DIR/Cargo.toml" ] || fail "Cargo.toml not found under $CODE_DIR"
    cd "$CODE_DIR"
    local status
    if [ -n "${MOO_DEV_TEST_GIT_STATUS:-}" ]; then
        status="$MOO_DEV_TEST_GIT_STATUS"
    elif command -v git >/dev/null 2>&1; then
        status="$(git status --short 2>/dev/null || true)"
    else
        status=""
    fi
    if [ -n "$status" ]; then
        warn "git working tree is dirty:"
        printf '%s\n' "$status" >&2
        if [ "$REQUIRE_CLEAN_GIT" = "1" ]; then
            fail "MOO_DEV_REQUIRE_CLEAN_GIT=1 rejects dirty git status"
        fi
    fi
}

check_toolchain() {
    log "[check] toolchain"
    require_command bash
    require_command cargo
    require_command rustc
    require_command kill
    require_command sleep
    require_command test
    require_command timeout
}

check_opend() {
    log "[check] OpenD $MOO_OPEND_HOST:$MOO_OPEND_PORT"
    if [ "${MOO_DEV_TEST_OPEND_REACHABLE:-}" = "1" ]; then
        return 0
    fi
    if [ "${MOO_DEV_TEST_OPEND_REACHABLE:-}" = "0" ]; then
        fail "OpenD TCP check failed for $MOO_OPEND_HOST:$MOO_OPEND_PORT; start OpenD or set MOO_OPEND_HOST/MOO_OPEND_PORT. Daemon was not started."
    fi
    timeout 2 bash -c "</dev/tcp/$MOO_OPEND_HOST/$MOO_OPEND_PORT" >/dev/null 2>&1 || \
        fail "OpenD TCP check failed for $MOO_OPEND_HOST:$MOO_OPEND_PORT; start OpenD or set MOO_OPEND_HOST/MOO_OPEND_PORT. Daemon was not started."
}

build_binaries() {
    if [ "$SKIP_BUILD" = "1" ]; then
        log "[build] skipped"
        [ -x "$DAEMON_BIN" ] || fail "MOO_DEV_SKIP_BUILD=1 but daemon binary is not executable: $DAEMON_BIN"
        [ -x "$TUI_BIN" ] || fail "MOO_DEV_SKIP_BUILD=1 but TUI binary is not executable: $TUI_BIN"
        return 0
    fi
    log "[build] moo-daemon + moo-tui"
    cargo build --bin moo-daemon --bin moo-tui
}

status_probe() {
    if [ -n "${MOO_DEV_TEST_READY_FILE:-}" ]; then
        [ -f "$MOO_DEV_TEST_READY_FILE" ]
        return $?
    fi
    [ -x "$TUI_BIN" ] || return 1
    timeout 5 "$TUI_BIN" --socket "$MOO_IPC_SOCKET_PATH" --all >/dev/null 2>&1
}

inspect_socket() {
    log "[daemon] inspecting socket $MOO_IPC_SOCKET_PATH"
    if [ ! -e "$MOO_IPC_SOCKET_PATH" ]; then
        return 0
    fi
    if is_socket_path "$MOO_IPC_SOCKET_PATH"; then
        if status_probe; then
            REUSED_DAEMON=1
            log "[daemon] reusing existing daemon"
            return 0
        fi
        log "[daemon] removing stale Unix socket $MOO_IPC_SOCKET_PATH"
        rm -f "$MOO_IPC_SOCKET_PATH"
        return 0
    fi
    fail "IPC socket path exists and is not a Unix socket; refusing to delete: $MOO_IPC_SOCKET_PATH"
}

validate_pid_file_before_start() {
    if [ ! -e "$MOO_DEV_DAEMON_PID_FILE" ]; then
        return 0
    fi
    if [ ! -f "$MOO_DEV_DAEMON_PID_FILE" ]; then
        fail "PID path exists but is not a regular file: $MOO_DEV_DAEMON_PID_FILE"
    fi
    local pid
    pid="$(cat "$MOO_DEV_DAEMON_PID_FILE" 2>/dev/null || true)"
    is_numeric_pid "$pid" || fail "PID file contains a non-numeric PID: $MOO_DEV_DAEMON_PID_FILE"
    if pid_alive "$pid"; then
        fail "PID file points to a live process ($pid); refusing to overwrite: $MOO_DEV_DAEMON_PID_FILE"
    fi
    warn "removing stale script PID file $MOO_DEV_DAEMON_PID_FILE"
    rm -f "$MOO_DEV_DAEMON_PID_FILE"
}

start_daemon_if_needed() {
    if [ "$REUSED_DAEMON" -eq 1 ]; then
        return 0
    fi
    validate_pid_file_before_start
    log "[daemon] starting"
    : > "$MOO_DEV_DAEMON_LOG"
    "$DAEMON_BIN" >"$MOO_DEV_DAEMON_LOG" 2>&1 &
    DAEMON_PID=$!
    DAEMON_STARTED=1
    printf '%s\n' "$DAEMON_PID" > "$MOO_DEV_DAEMON_PID_FILE"
    local i=0
    while [ "$i" -lt "${MOO_DEV_READY_ATTEMPTS:-50}" ]; do
        if status_probe; then
            log "[daemon] ready"
            return 0
        fi
        if ! pid_alive "$DAEMON_PID"; then
            break
        fi
        sleep "${MOO_DEV_READY_SLEEP:-0.2}"
        i=$((i + 1))
    done
    warn "daemon did not become ready; log tail follows ($MOO_DEV_DAEMON_LOG)"
    tail -n 80 "$MOO_DEV_DAEMON_LOG" >&2 || true
    fail "daemon readiness timeout"
}

launch_tui() {
    log "[tui] launching"
    log "[tui] controls: q quit | d refresh detail feeds | Tab toggle logical watchlist focus | h/? help"
    "$TUI_BIN" --socket "$MOO_IPC_SOCKET_PATH"
}

main() {
    parse_args "$@"
    init_env
    trap cleanup EXIT INT TERM
    check_repo
    check_toolchain
    check_opend
    build_binaries
    inspect_socket
    if [ "${MOO_DEV_TEST_EXIT_AFTER:-}" = "socket" ]; then
        return 0
    fi
    start_daemon_if_needed
    if [ "${MOO_DEV_TEST_EXIT_AFTER:-}" = "ready" ]; then
        return 0
    fi
    launch_tui
}

main "$@"
