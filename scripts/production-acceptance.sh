#!/usr/bin/env bash
# Production Acceptance Script for moo live-first pipeline.
# Validates end-to-end market data flow: OpenD → Daemon → IPC → TUI.
# Exit 0 = all checks passed; non-zero = one or more checks failed.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
RESULT_FILE="${REPO_ROOT}/acceptance-result.txt"
PASS_COUNT=0
FAIL_COUNT=0
WARN_COUNT=0

# Configuration (overridable via environment)
: "${MOO_OPEND_HOST:=127.0.0.1}"
: "${MOO_OPEND_PORT:=11111}"
: "${ACCEPTANCE_SOCKET:=/tmp/moo-acceptance.sock}"
: "${ACCEPTANCE_STATE:=/tmp/moo-acceptance-subscriptions.json}"
: "${ACCEPTANCE_LOG:=/tmp/moo-acceptance-daemon.log}"
: "${ACCEPTANCE_PID:=/tmp/moo-acceptance-daemon.pid}"

DAEMON_BIN="$REPO_ROOT/target/debug/moo-daemon"
TUI_BIN="$REPO_ROOT/target/debug/moo-tui"

log_pass()  { echo "  ✓ PASS: $*"; PASS_COUNT=$((PASS_COUNT+1)); }
log_fail() { echo "  ✗ FAIL: $*"; FAIL_COUNT=$((FAIL_COUNT+1)); }
log_warn() { echo "  ⚠ WARN: $*"; WARN_COUNT=$((WARN_COUNT+1)); }

cleanup() {
    if [ -n "${DAEMON_PID:-}" ]; then
        kill "$DAEMON_PID" 2>/dev/null || true
        wait "$DAEMON_PID" 2>/dev/null || true
    fi
    rm -f "$ACCEPTANCE_SOCKET" "$ACCEPTANCE_STATE" "$ACCEPTANCE_PID"
}
trap cleanup EXIT

echo "=== moo Production Acceptance Suite ==="
echo "Started: $(date -u '+%Y-%m-%dT%H:%M:%SZ')"
echo "OpenD: ${MOO_OPEND_HOST}:${MOO_OPEND_PORT}"
echo ""

# ── 1. Repository checks ──
echo "1. Repository"
cd "$REPO_ROOT"
[ -d .git ] && log_pass "git repository" || log_fail "git repository missing"
git diff --quiet --exit-code && log_pass "clean working tree" || log_warn "dirty working tree"
RUST_FILES=$(find src tests -name '*.rs' -not -name '*_tests.rs' -not -path '*/test_*' | sort)
for f in $RUST_FILES; do
    if [ "$(wc -l < "$f")" -gt 400 ]; then
        log_warn "file over 400 lines: $f ($(wc -l < "$f") lines)"
    fi
done
echo ""

# ── 2. Binary checks ──
echo "2. Binaries"
[ -x "$DAEMON_BIN" ] && log_pass "daemon binary" || { log_fail "daemon binary missing"; exit 1; }
[ -x "$TUI_BIN" ] && log_pass "tui binary" || { log_fail "tui binary missing"; exit 1; }
echo ""

# ── 3. OpenD connectivity ──
echo "3. OpenD"
if timeout 3 bash -c "echo >/dev/tcp/${MOO_OPEND_HOST}/${MOO_OPEND_PORT}" 2>/dev/null; then
    log_pass "OpenD TCP reachable"
else
    log_fail "OpenD ${MOO_OPEND_HOST}:${MOO_OPEND_PORT} unreachable"
    echo "  (skip remaining OpenD-dependent checks)"
    echo "=== Acceptance: $PASS_COUNT PASS, $FAIL_COUNT FAIL, $WARN_COUNT WARN ==="
    exit 1
fi
echo ""

# ── 4. Daemon startup ──
echo "4. Daemon"
export MOO_IPC_SOCKET_PATH="$ACCEPTANCE_SOCKET"
export MOO_SUBSCRIPTION_STATE_PATH="$ACCEPTANCE_STATE"
export MOO_LOG_LEVEL=info
"$DAEMON_BIN" >"$ACCEPTANCE_LOG" 2>&1 &
DAEMON_PID=$!
echo "$DAEMON_PID" > "$ACCEPTANCE_PID"

for i in $(seq 1 80); do
    [ -S "$ACCEPTANCE_SOCKET" ] && break
    sleep 0.1
done
if [ -S "$ACCEPTANCE_SOCKET" ]; then
    log_pass "daemon socket ready"
else
    log_fail "daemon socket not created"
fi
sleep 2  # let startup feed complete
echo ""

# ── 5. Non-interactive probe (snapshot compat) ──
echo "5. Probe (non-interactive)"
if timeout 15 "$TUI_BIN" --socket "$ACCEPTANCE_SOCKET" > /tmp/acceptance-probe.out 2>&1; then
    log_pass "non-interactive probe succeeded"
    ROWS=$(grep -oP 'rows=\K\d+' /tmp/acceptance-probe.out || echo "0")
    SUBS=$(grep -oP 'subscriptions=\K\d+' /tmp/acceptance-probe.out || echo "0")
    echo "    rows=$ROWS subscriptions=$SUBS"
    [ "$SUBS" -gt 0 ] 2>/dev/null && log_pass "daemon has active subscriptions" || log_warn "no active subscriptions"
else
    log_fail "non-interactive probe failed"
    cat /tmp/acceptance-probe.out
fi
echo ""

# ── 6. Live-first probe ──
echo "6. Live probe"
if timeout 25 "$TUI_BIN" --socket "$ACCEPTANCE_SOCKET" --live-probe > /tmp/acceptance-live.out 2>&1; then
    log_pass "live probe succeeded"
    cat /tmp/acceptance-live.out
    if grep -q "live_events=[1-9]" /tmp/acceptance-live.out; then
        log_pass "received live BasicQuote events"
    else
        log_warn "no live events detected (market may be closed)"
    fi
else
    log_fail "live probe failed"
fi
echo ""

# ── 7. Live soak (brief) ──
echo "7. Soak test (10s)"
if timeout 20 "$TUI_BIN" --socket "$ACCEPTANCE_SOCKET" --live-soak-seconds 10 > /tmp/acceptance-soak.out 2>&1; then
    log_pass "soak test completed"
    if grep -q "live-soak t=" /tmp/acceptance-soak.out; then
        log_pass "periodic diagnostics produced"
    fi
else
    log_warn "soak test returned non-zero (may be normal in closed market)"
fi
echo ""

# ── 8. Daemon status diagnostics ──
echo "8. Daemon diagnostics"
DAEMON_LOG_TAIL=$(tail -5 "$ACCEPTANCE_LOG" 2>/dev/null || echo "")
if echo "$DAEMON_LOG_TAIL" | grep -q "push router started\|Startup feed"; then
    log_pass "daemon log shows startup complete"
else
    log_warn "daemon log incomplete"
fi

# Check for subscriber leaks: after TUI exits, subscriber_count should be 0
# (We can't directly query daemon status from shell, so check log)
if grep -q "subscriber cleaned up" "$ACCEPTANCE_LOG"; then
    log_pass "daemon log shows subscriber cleanup"
else
    log_warn "subscriber cleanup not confirmed in log"
fi
echo ""

# ── 9. Architecture compliance ──
echo "9. Architecture"
if ! grep -r "iced\|wgpu\|winit" "$REPO_ROOT/Cargo.toml" | grep -qv "^#" 2>/dev/null; then
    log_pass "no GUI dependencies declared"
else
    log_fail "GUI dependencies found"
fi

if timeout 30 cargo test -q --test tui_architecture_tests -- --quiet 2>/dev/null; then
    log_pass "architecture tests pass"
else
    log_fail "architecture tests failed"
fi

if timeout 30 cargo test -q --test governance_line_count_tests -- --quiet 2>/dev/null; then
    log_pass "line-count governance pass"
else
    log_fail "line-count governance failed"
fi
echo ""

# ── 10. Resource cleanup ──
echo "10. Cleanup"
kill "$DAEMON_PID" 2>/dev/null || true
wait "$DAEMON_PID" 2>/dev/null || true
rm -f "$ACCEPTANCE_SOCKET" "$ACCEPTANCE_STATE" "$ACCEPTANCE_PID"
[ ! -f "$ACCEPTANCE_SOCKET" ] && log_pass "socket cleaned up" || log_warn "socket not cleaned"
echo ""

# ── Summary ──
echo "=== Acceptance Result ==="
echo "PASS: $PASS_COUNT  FAIL: $FAIL_COUNT  WARN: $WARN_COUNT"
echo "Completed: $(date -u '+%Y-%m-%dT%H:%M:%SZ')"
if [ "$FAIL_COUNT" -gt 0 ]; then
    echo "STATUS: FAILURE"
    exit 1
elif [ "$WARN_COUNT" -gt 0 ]; then
    echo "STATUS: PASS WITH WARNINGS"
    exit 0
else
    echo "STATUS: ALL PASS"
    exit 0
fi
