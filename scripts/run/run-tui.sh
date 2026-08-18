#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
CODE_DIR="$(cd "$SCRIPT_DIR/../.." && pwd)"

DAEMON_STARTED=0
DAEMON_PID=""
REUSED_DAEMON=0
STATE_PATH_WAS_EXPLICIT=0
KEEP_DAEMON="${MOO_DEV_KEEP_DAEMON:-0}"
SKIP_BUILD="${MOO_DEV_SKIP_BUILD:-0}"
REQUIRE_CLEAN_GIT="${MOO_DEV_REQUIRE_CLEAN_GIT:-0}"
TUI_BIN_OVERRIDE="${MOO_TUI_BIN_OVERRIDE:-}"
TRACE_MODE=0
TRACE_LOG=""

log() { printf '%s\n' "$*"; }
warn() { printf 'WARNING: %s\n' "$*" >&2; }
fail() { printf 'ERROR: %s\n' "$*" >&2; exit 1; }

usage() {
    cat <<'USAGE'
Usage: scripts/run-tui.sh [--trace] [--skip-build] [--require-clean] [--keep-daemon] [--help]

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
  MOO_RUNTIME_MODE                compatibility mode: live (default) or debug
  MOO_TRACE_DIR                   trace log directory (default: /tmp)

Modes:
  (default)                       normal launcher; no runtime trace logging
  --trace                         enable Timeline and terminal stdout-delivery diagnostics.
                                  Redirect only TUI stderr to a timestamped log file.
                                  Keep TUI stdout attached to the real terminal/Kitty session.

Examples:
  scripts/run-tui.sh --trace
  MOO_TRACE_DIR="$HOME/.cache/moo-traces" scripts/run-tui.sh --trace
USAGE
}

parse_args() {
    while [ "$#" -gt 0 ]; do
        case "$1" in
            --trace) TRACE_MODE=1 ;;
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
    if [ "$TRACE_MODE" -eq 1 ] && [ -n "$TRACE_LOG" ]; then
        if [ ! -s "$TRACE_LOG" ]; then
            printf 'TRACE_LOG_EMPTY child_exit_code=%s\n' "$status" >>"$TRACE_LOG"
            warn "trace log was empty; fallback diagnostic added: $TRACE_LOG"
        fi
        printf '\nRuntime trace saved to:\n\n%s\n' "$TRACE_LOG"
    fi
    exit "$status"
}

init_env() {
    export MOO_OPEND_HOST="${MOO_OPEND_HOST:-127.0.0.1}"
    export MOO_OPEND_PORT="${MOO_OPEND_PORT:-11111}"
    if [ -n "${MOO_IPC_SOCKET_PATH+x}" ]; then
        SOCKET_WAS_EXPLICIT=1
    else
        SOCKET_WAS_EXPLICIT=0
    fi
    export MOO_IPC_SOCKET_PATH="${MOO_IPC_SOCKET_PATH:-/tmp/moo-dev.sock}"
    if [ -n "${MOO_SUBSCRIPTION_STATE_PATH+x}" ]; then
        STATE_PATH_WAS_EXPLICIT=1
    fi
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
    if [ "$SKIP_BUILD" = "1" ]; then
        [ -x "$DAEMON_BIN" ] || fail "MOO_DEV_SKIP_BUILD=1 but daemon binary is not executable: $DAEMON_BIN"
        [ -x "$TUI_BIN" ] || fail "MOO_DEV_SKIP_BUILD=1 but TUI binary is not executable: $TUI_BIN"
    fi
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

write_daemon_fingerprint() {
    local phase="$1" pid="$2" output_dir="${MOO_CAPTURE_OUTPUT:-}"
    [ -n "$output_dir" ] || return 0
    is_numeric_pid "$pid" || return 0
    mkdir -p -- "$output_dir"
    DAEMON_FINGERPRINT_PHASE="$phase" \
    DAEMON_FINGERPRINT_PID="$pid" \
    DAEMON_FINGERPRINT_EXPECTED="$DAEMON_BIN" \
    DAEMON_FINGERPRINT_SOCKET="$MOO_IPC_SOCKET_PATH" \
    python3 - "$output_dir/daemon-fingerprint-$phase.json" <<'PY'
import hashlib, json, os, pathlib, sys
pid = os.environ["DAEMON_FINGERPRINT_PID"]
expected = pathlib.Path(os.environ["DAEMON_FINGERPRINT_EXPECTED"])
def sha(path):
    try:
        h = hashlib.sha256()
        with open(path, "rb") as f:
            for chunk in iter(lambda: f.read(1024 * 1024), b""):
                h.update(chunk)
        return h.hexdigest()
    except OSError:
        return None
proc = pathlib.Path("/proc") / pid
exe_link = os.path.realpath(proc / "exe") if proc.exists() else None
starttime = None
try:
    fields = (proc / "stat").read_text().split()
    starttime = int(fields[21])
except (OSError, ValueError, IndexError):
    pass
record = {
    "phase": os.environ["DAEMON_FINGERPRINT_PHASE"],
    "pid": int(pid),
    "socket": os.environ["DAEMON_FINGERPRINT_SOCKET"],
    "expected_binary": str(expected),
    "expected_sha256": sha(expected),
    "proc_exe": str(proc / "exe") if proc.exists() else None,
    "resolved_exe": exe_link,
    "proc_exe_sha256": sha(proc / "exe") if proc.exists() else None,
    "starttime_ticks": starttime,
}
pathlib.Path(sys.argv[1]).write_text(json.dumps(record, indent=2) + "\n")
PY
}

build_binaries() {
    if [ "$SKIP_BUILD" = "1" ]; then
        log "[build] skipped"
        [ -x "$DAEMON_BIN" ] || fail "MOO_DEV_SKIP_BUILD=1 but daemon binary is not executable: $DAEMON_BIN"
        [ -x "$TUI_BIN" ] || fail "MOO_DEV_SKIP_BUILD=1 but TUI binary is not executable: $TUI_BIN"
        return 0
    fi
    log "[build] moo-daemon + moo-tui"
    # The workspace root has no default package owning either binary. Keep
    # package/bin selection explicit so capture and normal development launches
    # fail early and clearly instead of asking Cargo to infer a package.
    cargo build -p moo-daemon-core --bin moo-daemon
    cargo build -p moo-tui-core --bin moo-tui
}

status_probe() {
    if [ -n "${MOO_DEV_TEST_READY_FILE:-}" ]; then
        [ -f "$MOO_DEV_TEST_READY_FILE" ]
        return $?
    fi
    [ -x "$TUI_BIN" ] || return 1
    timeout 5 "$TUI_BIN" --socket "$MOO_IPC_SOCKET_PATH" --probe >/dev/null 2>&1
}

process_executable() {
    readlink -f "/proc/$1/exe" 2>/dev/null | sed 's/ (deleted)$//'
}

process_command() {
    tr '\0' ' ' < "/proc/$1/cmdline" 2>/dev/null || true
}

process_env_value() {
    local pid="$1" name="$2"
    tr '\0' '\n' < "/proc/$pid/environ" 2>/dev/null | sed -n "s/^${name}=//p" | head -n 1
}

validate_running_daemon_config() {
    local pid="$1" actual
    actual="$(process_env_value "$pid" MOO_IPC_SOCKET_PATH)"
    [ -z "$actual" ] || [ "$actual" = "$MOO_IPC_SOCKET_PATH" ] || \
        fail "running moo-daemon IPC socket mismatch: requested=$MOO_IPC_SOCKET_PATH actual=$actual"
    actual="$(process_env_value "$pid" MOO_SUBSCRIPTION_STATE_PATH)"
    if [ -n "$actual" ] && [ "$actual" != "$MOO_SUBSCRIPTION_STATE_PATH" ]; then
        if [ "$STATE_PATH_WAS_EXPLICIT" -eq 1 ]; then
            fail "running moo-daemon state path mismatch: requested=$MOO_SUBSCRIPTION_STATE_PATH actual=$actual"
        fi
        MOO_SUBSCRIPTION_STATE_PATH="$actual"
        export MOO_SUBSCRIPTION_STATE_PATH
        log "[daemon] adopting authoritative subscription state path $MOO_SUBSCRIPTION_STATE_PATH"
    fi
    if [ -n "${MOO_WATCHLIST_GROUP:-}" ]; then
        actual="$(process_env_value "$pid" MOO_WATCHLIST_GROUP)"
        [ "$actual" = "$MOO_WATCHLIST_GROUP" ] || \
            fail "running moo-daemon watchlist group mismatch: requested=$MOO_WATCHLIST_GROUP actual=${actual:-<unset>}"
    fi
}

wait_for_existing_daemon() {
    local pid="$1" attempt=1 attempts="${MOO_DEV_REUSE_READY_ATTEMPTS:-20}"
    local sleep_seconds="${MOO_DEV_REUSE_READY_SLEEP:-0.25}" last_error=""
    while [ "$attempt" -le "$attempts" ]; do
        pid_alive "$pid" || fail "moo-daemon exited while waiting for IPC readiness: pid=$pid"
        if [ -e "$MOO_IPC_SOCKET_PATH" ] && ! is_socket_path "$MOO_IPC_SOCKET_PATH"; then
            fail "IPC socket path exists and is not a Unix socket: $MOO_IPC_SOCKET_PATH"
        fi
        if is_socket_path "$MOO_IPC_SOCKET_PATH"; then
            [ "$(stat -c %u "$MOO_IPC_SOCKET_PATH")" = "$(id -u)" ] || \
                fail "IPC socket is not owned by the current user: $MOO_IPC_SOCKET_PATH"
            if status_probe; then
                log "[daemon] IPC healthy on attempt=$attempt"
                return 0
            fi
            last_error="typed IPC status unavailable"
        else
            last_error="IPC socket path absent"
        fi
        [ "$attempt" -lt "$attempts" ] && sleep "$sleep_seconds"
        attempt=$((attempt + 1))
    done
    fail "moo-daemon remained alive but IPC did not become healthy after $attempts attempts: pid=$pid socket=$MOO_IPC_SOCKET_PATH last_error=$last_error; use an explicit restart if the socket pathname was removed"
}

resolve_pid_file() {
    # First consult daemon-owned runtime metadata. This handles a daemon
    # started outside this shell (and therefore without the script PID file)
    # without using pgrep or starting a competing instance.
    discover_existing_daemon && return 0
    [ -e "$MOO_DEV_DAEMON_PID_FILE" ] || return 0
    [ -f "$MOO_DEV_DAEMON_PID_FILE" ] || \
        fail "PID path exists but is not a regular file: $MOO_DEV_DAEMON_PID_FILE"
    local pid expected_exe actual_exe command owner_uid
    pid="$(cat "$MOO_DEV_DAEMON_PID_FILE" 2>/dev/null || true)"
    is_numeric_pid "$pid" || fail "PID file contains a non-numeric PID: $MOO_DEV_DAEMON_PID_FILE"
    if ! pid_alive "$pid"; then
        warn "removing stale script PID file $MOO_DEV_DAEMON_PID_FILE"
        rm -f "$MOO_DEV_DAEMON_PID_FILE"
        return 0
    fi
    owner_uid="$(awk '/^Uid:/{print $2}' "/proc/$pid/status" 2>/dev/null || true)"
    [ "$owner_uid" = "$(id -u)" ] || fail "PID $pid is owned by another user; refusing to reuse or kill it"
    expected_exe="$(readlink -f "$DAEMON_BIN")"
    actual_exe="$(process_executable "$pid")"
    command="$(process_command "$pid")"
    if [ "$actual_exe" != "$expected_exe" ] && [[ "$command" != *"$expected_exe"* ]]; then
        fail "PID file points to unrelated live process pid=$pid executable=${actual_exe:-unknown} command=${command:-unknown}"
    fi
    validate_running_daemon_config "$pid"
    wait_for_existing_daemon "$pid"
    REUSED_DAEMON=1
    log "[daemon] reusing healthy moo-daemon pid=$pid socket=$MOO_IPC_SOCKET_PATH"
}

inspect_socket() {
    log "[daemon] inspecting socket $MOO_IPC_SOCKET_PATH"
    [ "$REUSED_DAEMON" -eq 0 ] || return 0
    if [ ! -e "$MOO_IPC_SOCKET_PATH" ]; then
        return 0
    fi
    if is_socket_path "$MOO_IPC_SOCKET_PATH"; then
        log "[daemon] removing stale Unix socket $MOO_IPC_SOCKET_PATH"
        rm -f "$MOO_IPC_SOCKET_PATH"
        return 0
    fi
    fail "IPC socket path exists and is not a Unix socket; refusing to delete: $MOO_IPC_SOCKET_PATH"
}

validate_pid_file_before_start() {
    [ ! -e "$MOO_DEV_DAEMON_PID_FILE" ] || \
        fail "PID file unexpectedly exists after daemon-state resolution: $MOO_DEV_DAEMON_PID_FILE"
}

discover_existing_daemon() {
    # Ask the daemon's own lifecycle/status command for its identity.  The
    # normal launcher defaults to /tmp/moo-dev.sock, while the daemon's
    # repository config defaults to /tmp/moo.sock; status metadata is the
    # authoritative bridge between those paths.  An explicitly supplied
    # socket is honored and is never silently replaced by an unrelated daemon.
    local status_output status_code=0 status_socket status_pid expected_exe actual_exe expected_sha actual_sha
    local status_timeout="${MOO_DEV_STATUS_TIMEOUT_SEC:-2}"
    if [ -S "$MOO_IPC_SOCKET_PATH" ]; then
        status_output="$(timeout "$status_timeout" "$DAEMON_BIN" status 2>&1)" || status_code=$?
    elif [ "$SOCKET_WAS_EXPLICIT" -eq 1 ]; then
        return 1
    else
        status_output="$(timeout "$status_timeout" env -u MOO_IPC_SOCKET_PATH "$DAEMON_BIN" status 2>&1)" || status_code=$?
    fi

    if [ "$status_code" -eq 124 ]; then
        return 1
    fi

    case "$status_code" in        3)
            return 1
            ;;
        0)
            ;;
        5|6)
            fail "existing moo-daemon is unhealthy or incompatible; status command returned $status_code: ${status_output//$'\\n'/; }"
            ;;
        *)
            fail "could not determine existing moo-daemon ownership (status=$status_code): ${status_output//$'\\n'/; }"
            ;;
    esac

    status_pid="$(printf '%s\\n' "$status_output" | awk -F= '$1 == "pid" { print $2; exit }')"
    status_socket="$(printf '%s\\n' "$status_output" | awk -F= '$1 == "socket" { print substr($0, index($0, "=") + 1); exit }')"
    is_numeric_pid "$status_pid" || \
        fail "existing moo-daemon reported healthy status but no numeric PID: ${status_output//$'\\n'/; }"
    [ -n "$status_socket" ] || \
        fail "existing moo-daemon reported healthy status but no socket path: ${status_output//$'\\n'/; }"
    [ -S "$status_socket" ] || \
        fail "existing moo-daemon PID $status_pid reported unavailable socket $status_socket"
    [ "$(stat -c %u "$status_socket" 2>/dev/null || true)" = "$(id -u)" ] || \
        fail "existing moo-daemon socket is not owned by the current user: pid=$status_pid socket=$status_socket"

    expected_exe="$(readlink -f "$DAEMON_BIN")"
    actual_exe="$(process_executable "$status_pid")"
    if [ "$actual_exe" != "$expected_exe" ]; then
        fail "existing moo-daemon conflict: pid=$status_pid executable=${actual_exe:-unknown}; expected=$expected_exe; socket=$status_socket"
    fi
    expected_sha="$(sha256sum "$expected_exe" 2>/dev/null | awk '{print $1}')"
    actual_sha="$(sha256sum "/proc/$status_pid/exe" 2>/dev/null | awk '{print $1}')"
    if [ "${MOO_RUNTIME_MODE:-live}" = "debug" ] && [ -n "$expected_sha" ] && [ -n "$actual_sha" ] && [ "$expected_sha" != "$actual_sha" ]; then
        fail "existing moo-daemon binary is stale: pid=$status_pid socket=$status_socket running_sha=$actual_sha expected_sha=$expected_sha; restart the daemon explicitly before capture"
    elif [ -n "$expected_sha" ] && [ -n "$actual_sha" ] && [ "$expected_sha" != "$actual_sha" ]; then
        warn "live mode: daemon SHA differs from launcher build; IPC compatibility handshake will decide reuse"
    fi

    MOO_IPC_SOCKET_PATH="$status_socket"
    export MOO_IPC_SOCKET_PATH
    if [ "$STATE_PATH_WAS_EXPLICIT" -eq 0 ]; then
        local authoritative_state_path
        authoritative_state_path="$(process_env_value "$status_pid" MOO_SUBSCRIPTION_STATE_PATH)"
        if [ -n "$authoritative_state_path" ]; then
            MOO_SUBSCRIPTION_STATE_PATH="$authoritative_state_path"
            export MOO_SUBSCRIPTION_STATE_PATH
            log "[daemon] adopting authoritative subscription state path $MOO_SUBSCRIPTION_STATE_PATH"
        fi
    fi
    validate_running_daemon_config "$status_pid"
    if ! status_probe; then
        fail "existing moo-daemon PID $status_pid is not healthy on socket $status_socket"
    fi
    DAEMON_PID="$status_pid"
    REUSED_DAEMON=1
    log "[daemon] reusing healthy existing moo-daemon pid=$DAEMON_PID socket=$MOO_IPC_SOCKET_PATH"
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
    log "[daemon] started pid=$DAEMON_PID"
    printf '%s\n' "$DAEMON_PID" > "$MOO_DEV_DAEMON_PID_FILE"
    local ready_timeout="${MOO_DAEMON_READY_TIMEOUT_SEC:-30}"
    if ! is_numeric_pid "$ready_timeout" 2>/dev/null && ! [[ "$ready_timeout" =~ ^[0-9]+$ ]]; then
        fail "MOO_DAEMON_READY_TIMEOUT_SEC must be a positive integer; got: $ready_timeout"
    fi
    if [ "$ready_timeout" -le 0 ]; then
        fail "MOO_DAEMON_READY_TIMEOUT_SEC must be positive; got: $ready_timeout"
    fi
    local deadline
    deadline=$(($(date +%s) + ready_timeout))
    local report_interval=5
    local next_report=$(( $(date +%s) + report_interval ))
    log "[daemon] waiting for readiness (timeout=${ready_timeout}s)"
    while true; do
        if status_probe; then
            log "[daemon] ready"
            write_daemon_fingerprint post-start "$DAEMON_PID"
            return 0
        fi
        if ! pid_alive "$DAEMON_PID"; then
            log "[daemon] exited before ready (exit status from wait)"
            break
        fi
        local now
        now=$(date +%s)
        if [ "$now" -ge "$deadline" ]; then
            warn "daemon did not become ready within ${ready_timeout}s; log tail follows ($MOO_DEV_DAEMON_LOG)"
            tail -n 80 "$MOO_DEV_DAEMON_LOG" >&2 || true
            fail "daemon readiness timeout after ${ready_timeout}s"
        fi
        if [ "$now" -ge "$next_report" ]; then
            log "[daemon] still waiting for readiness (elapsed ~$((ready_timeout - (deadline - now)))s)"
            next_report=$((now + report_interval))
        fi
        sleep 0.5
    done
    warn "daemon exited before ready; log tail follows ($MOO_DEV_DAEMON_LOG)"
    tail -n 80 "$MOO_DEV_DAEMON_LOG" >&2 || true
    fail "daemon exited before ready"
}

prepare_trace_log() {
    local trace_dir candidate stamp suffix resolved_dir
    trace_dir="${MOO_TRACE_DIR:-/tmp}"
    if ! mkdir -p -- "$trace_dir"; then
        fail "trace directory cannot be created: $trace_dir"
    fi
    if [ ! -d "$trace_dir" ]; then
        fail "trace directory is not a directory: $trace_dir"
    fi
    if [ ! -w "$trace_dir" ]; then
        fail "trace directory is not writable: $trace_dir"
    fi
    resolved_dir="$(cd -- "$trace_dir" && pwd -P)" ||
        fail "trace directory cannot be resolved: $trace_dir"
    stamp="$(date +%Y%m%d-%H%M%S)"
    suffix=0
    while :; do
        if [ "$suffix" -eq 0 ]; then
            candidate="$resolved_dir/moo-runtime-${stamp}.log"
        else
            candidate="$resolved_dir/moo-runtime-${stamp}-${suffix}.log"
        fi
        if (set -C; : > "$candidate") 2>/dev/null; then
            TRACE_LOG="$candidate"
            return 0
        fi
        if [ "$suffix" -ge 10000 ]; then
            fail "trace log file cannot be opened without overwriting an existing file: $candidate"
        fi
        suffix=$((suffix + 1))
    done
}

launch_tui() {
    log "[tui] launching"
    log "[tui] controls: q quit | d refresh detail feeds | Tab cycle panels | w toggle Tabs/Symbols | h/? help"
    local tui_command="$TUI_BIN"
    if [ -n "$TUI_BIN_OVERRIDE" ]; then
        [ -f "$TUI_BIN_OVERRIDE" ] || fail "MOO_TUI_BIN_OVERRIDE is not a regular file: $TUI_BIN_OVERRIDE"
        [ -x "$TUI_BIN_OVERRIDE" ] || fail "MOO_TUI_BIN_OVERRIDE is not executable: $TUI_BIN_OVERRIDE"
        tui_command="$TUI_BIN_OVERRIDE"
    fi
    if [ "$TRACE_MODE" -eq 1 ]; then
        prepare_trace_log
        log "[tui] trace mode enabled"
        env MOO_TIMELINE_REFRESH_TRACE=1 MOO_STDOUT_TRACE=1 MOO_TRACE_LOG="$TRACE_LOG" \
            "$tui_command" --socket "$MOO_IPC_SOCKET_PATH" --mode "${MOO_RUNTIME_MODE:-live}" 2>"$TRACE_LOG"
    else
        "$tui_command" --socket "$MOO_IPC_SOCKET_PATH" --mode "${MOO_RUNTIME_MODE:-live}"
    fi
}

main() {
    parse_args "$@"
    init_env
    trap cleanup EXIT INT TERM
    check_repo
    check_toolchain
    check_opend
    # Resolve and fingerprint a reused daemon before Cargo can replace the
    # on-disk executable. This preserves a hashable /proc/<pid>/exe snapshot
    # while retaining the stale-daemon guard.
    resolve_pid_file
    if [ "$REUSED_DAEMON" -eq 1 ]; then
        write_daemon_fingerprint pre-build "$DAEMON_PID"
    fi
    inspect_socket
    build_binaries
    if [ "${MOO_DEV_TEST_EXIT_AFTER:-}" = "socket" ]; then
        return 0
    fi
    start_daemon_if_needed
    # Make the selected identity available to capture wrappers. For a reused
    # daemon this is not the script PID file, and for a newly started daemon it
    # is the PID that this launcher alone owns and may later stop.
    export MOO_DEV_SELECTED_DAEMON_PID="$DAEMON_PID"
    export MOO_DEV_SELECTED_DAEMON_SOCKET="$MOO_IPC_SOCKET_PATH"
    if [ "${MOO_DEV_TEST_EXIT_AFTER:-}" = "ready" ]; then
        return 0
    fi
    launch_tui
}

main "$@"
