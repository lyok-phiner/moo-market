#!/usr/bin/env bash
# Capture one normal moo-tui startup from the real Kitty terminal.
#
# The outer invocation delegates daemon lifecycle, build, readiness checks, and
# socket selection to the same launcher used by scripts/run-tui.sh.  The
# launcher invokes this file as its TUI override; the inner invocation then
# execs the P003 child-owned sampler.  This keeps the sampler's child attached
# directly to the user's stdin/stdout tty without a PID lookup or a PTY.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd -P)"
CODE_DIR="$(cd "$SCRIPT_DIR/.." && pwd -P)"

required_p056_capture_diagnostics() {
    [ "${MOO_INPUT_TRACE:-}" = "1" ] || return 1
    case ",${RUST_LOG:-}," in
        *,tui_input_trace=info,*) ;;
        *) return 1 ;;
    esac
    case ",${RUST_LOG:-}," in
        *,rs_benchmark_transaction=info,*) ;;
        *) return 1 ;;
    esac
}

# Lightweight contract test hook: validates the fail-closed preflight without
# a TTY, daemon, or TUI launch. The normal P056 path below supplies these
# values itself before validating the effective environment.
if [ "${MOO_P004_CAPTURE_CONTRACT_TEST:-0}" = "1" ]; then
    [ "${MOO_CAPTURE_ARTIFACT_PHASE:-}" = "P056" ] || exit 1
    required_p056_capture_diagnostics
    exit $?
fi

# P056 is a transaction-evidence capture, not a best-effort visual run. Set
# the required diagnostics before entering the launcher, then fail before any
# daemon/TUI launch if the effective contract is not present.
if [ "${MOO_CAPTURE_ARTIFACT_PHASE:-}" = "P056" ]; then
    export MOO_INPUT_TRACE=1
    export RUST_LOG="${RUST_LOG:-info},tui_input_trace=info,rs_benchmark_transaction=info"
    if ! required_p056_capture_diagnostics; then
        printf '%s\n' 'ERROR: P056 capture contract requires MOO_INPUT_TRACE=1, tui_input_trace=info, and rs_benchmark_transaction=info.' >&2
        exit 78
    fi
fi

if [ "${MOO_P004_CAPTURE_ENTRY:-0}" = "1" ]; then
    # This process is launched by run/run-tui.sh with the real socket argument.
    # Re-assert the P056 contract at the final TUI exec boundary because the
    # development launcher may sanitize/replace environment values.
    if [ "${MOO_CAPTURE_ARTIFACT_PHASE:-}" = "P056" ]; then
        export MOO_INPUT_TRACE=1
        export RUST_LOG="${RUST_LOG:-info}"
        case ",${RUST_LOG}," in *,tui_input_trace=info,*) ;; *) RUST_LOG="${RUST_LOG},tui_input_trace=info" ;; esac
        case ",${RUST_LOG}," in *,rs_benchmark_transaction=info,*) ;; *) RUST_LOG="${RUST_LOG},rs_benchmark_transaction=info" ;; esac
        export RUST_LOG
        required_p056_capture_diagnostics || {
            printf '%s\n' 'ERROR: P056 capture contract missing at final TUI exec boundary.' >&2
            exit 78
        }
    fi
    # The normal launcher's PID file is the authoritative daemon identity; no
    # pgrep/guessing is needed, and the user never edits a PID.
    socket="${2:-${MOO_IPC_SOCKET_PATH:-/tmp/moo-dev.sock}}"
    daemon_args=()
    daemon_pid="${MOO_DEV_SELECTED_DAEMON_PID:-}"
    pid_file="${MOO_DEV_DAEMON_PID_FILE:-/tmp/moo-dev-daemon.pid}"
    if [ -z "$daemon_pid" ] && [ -r "$pid_file" ]; then
        daemon_pid="$(<"$pid_file")"
    fi
    case "$daemon_pid" in
        ''|*[!0-9]*) ;;
        *)
            if [ -d "/proc/$daemon_pid" ]; then
                daemon_args=(--daemon-pid "$daemon_pid")
            fi
            ;;
    esac
    export MOO_RUNTIME_MODE=debug
    exec python3 "$CODE_DIR/scripts/p003-exact-kitty-capture.py" \
        --trace \
        "${daemon_args[@]}" \
        --output "${MOO_CAPTURE_OUTPUT:?missing capture artifact path}" \
        -- \
        "$CODE_DIR/target/debug/moo-tui" --socket "$socket" --mode debug
fi

if [ ! -t 0 ] || [ ! -t 1 ]; then
    printf '%s\n' 'ERROR: run this command directly in the real Kitty window (stdin and stdout must be ttys).' >&2
    exit 2
fi

cd "$CODE_DIR"
artifact_phase="${MOO_CAPTURE_ARTIFACT_PHASE:-P031}"
mkdir -p "$CODE_DIR/artifacts/$artifact_phase"
run_stamp="$(date -u +%Y%m%dT%H%M%SZ)"
# $$ makes an interrupted/repeated invocation unique even within one second.
output="$CODE_DIR/artifacts/$artifact_phase/direct-kitty/run-${run_stamp}-$$"

capture_daemon_evidence() {
    local runtime_dir pid_file identity_file log_path
    runtime_dir="${MOO_DAEMON_RUNTIME_DIR:-${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/moo}"
    pid_file="$runtime_dir/moo-daemon.pid"
    identity_file="$output/daemon-runtime-identity.json"
    if [ -f "$pid_file" ]; then
        cp -- "$pid_file" "$identity_file" 2>/dev/null || true
        log_path="$(python3 - "$pid_file" <<'PY'
import json, sys
try:
    print(json.load(open(sys.argv[1])).get("log_path", ""))
except (OSError, ValueError):
    pass
PY
)"
        if [ -n "$log_path" ] && [ -f "$log_path" ]; then
            cp -- "$log_path" "$output/daemon.log" 2>/dev/null || true
        fi
    fi
    # A daemon started by the normal development launcher writes this path;
    # retain it too when present. Reused-daemon evidence is never destructive.
    if [ -f "${MOO_DEV_DAEMON_LOG:-/tmp/moo-dev-daemon.log}" ]; then
        cp -- "${MOO_DEV_DAEMON_LOG:-/tmp/moo-dev-daemon.log}" "$output/daemon-dev.log" 2>/dev/null || true
    fi
}

# Do not use --skip-build: this is intentionally the normal development
# launcher path, including its normal build and daemon reuse/start behavior.
set +e
MOO_P004_CAPTURE_ENTRY=1 \
MOO_RS_TRACE=1 \
MOO_INPUT_TRACE="${MOO_INPUT_TRACE:-$([ "$artifact_phase" = "P051" ] || [ "$artifact_phase" = "P052" ] && printf 1 || printf 0)}" \
RUST_LOG="${RUST_LOG:-info}" \
MOO_TUI_BIN_OVERRIDE="$SCRIPT_DIR/p004-capture-real-kitty.sh" \
MOO_RUNTIME_MODE=debug \
MOO_CAPTURE_OUTPUT="$output" \
"$CODE_DIR/scripts/run-tui.sh"
status=$?
set -e
capture_daemon_evidence

printf 'P004_ARTIFACT=%s\n' "$output" >&2
printf 'P004 capture finished with status=%s\n' "$status" >&2
exit "$status"
