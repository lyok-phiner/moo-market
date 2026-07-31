#!/usr/bin/env bash
set -o errexit
set -o nounset
set -o pipefail

mode="${1:-}"
profile="${2:-}"
if [[ "$mode" != "targeted" && "$mode" != "phase" && "$mode" != "full" ]]; then
  echo "usage: $0 targeted|phase <timeline|ipc|daemon|domain>|full" >&2
  exit 2
fi
if [[ "$mode" == "phase" && "$profile" != "timeline" && "$profile" != "ipc" && "$profile" != "daemon" && "$profile" != "domain" ]]; then
  echo "usage: $0 phase <timeline|ipc|daemon|domain>" >&2
  exit 2
fi

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$root"

base_timeout="${MOO_TEST_TIMEOUT:-}"
timeout_for() {
  local default="$1"
  if [[ -n "$base_timeout" ]]; then echo "$base_timeout"; else echo "$default"; fi
}

RESULTS=()
declare -A STEP_DURATIONS
validation_started_at="$(date +%s)"
run_step() {
  local label="$1" timeout_seconds="$2" log_file="$3"
  shift 3
  local start end elapsed status pid
  start="$(date +%s)"
  echo "[START] $label"
  set +e
  if ! command -v timeout >/dev/null 2>&1; then
    echo "timeout command is required for bounded validation" >"$log_file"
    status=127
  else
    (
      while sleep 30; do
        elapsed=$(( $(date +%s) - start ))
        echo "[RUNNING] $label elapsed=${elapsed}s"
      done
    ) &
    heartbeat_pid=$!
    timeout --signal=TERM --kill-after=10s "${timeout_seconds}s" "$@" >"$log_file" 2>&1
    status=$?
    kill "$heartbeat_pid" 2>/dev/null || true
    wait "$heartbeat_pid" 2>/dev/null || true
  fi
  set -e
  cat "$log_file"
  end="$(date +%s)"
  elapsed=$((end-start))
  if [[ "$status" -eq 124 || "$status" -eq 137 ]]; then
    echo "[TIMEOUT] $label (${elapsed}s, ${timeout_seconds}s)"
    echo "complete log: $log_file"
    tail -50 "$log_file" || true
    return 124
  elif [[ "$status" -ne 0 ]]; then
    echo "[FAIL] $label (${elapsed}s, exit $status)"
    echo "complete log: $log_file"
    tail -50 "$log_file" || true
    return "$status"
  fi
  echo "[PASS] $label (${elapsed}s)"
  RESULTS+=("$label|PASS|${elapsed}s")
  STEP_DURATIONS["$label"]="$elapsed"
}

fingerprint() {
  {
    git rev-parse HEAD
    git diff --no-ext-diff
    git diff --no-ext-diff --cached
  } | sha256sum | awk '{print $1}'
}

if [[ "$mode" == "full" ]]; then
  full_fingerprint_file="/tmp/moo-validate-full.fingerprint"
  baseline_history_file="${MOO_VALIDATION_BASELINE_FILE:-/tmp/moo-validate-baselines.tsv}"
  regression_threshold="${MOO_VALIDATION_REGRESSION_PERCENT:-20}"
  current_fingerprint="$(fingerprint)"
  if [[ -d "$root/target/debug/.fingerprint" && -d "$root/target/debug/deps" ]]; then
    cache_state="warm"
  else
    cache_state="unknown"
  fi
  if [[ "${MOO_FORCE_FULL_VALIDATION:-0}" != "1" ]] && [[ -f "$full_fingerprint_file" ]] && [[ "$(<"$full_fingerprint_file")" == "$current_fingerprint" ]]; then
    echo "[SKIP] full validation already passed for current working tree"
    exit 0
  fi
fi

run_common() {
  run_step "cargo fmt --all --check" "$(timeout_for 120)" /tmp/moo-validate-fmt.log cargo fmt --all --check
}

case "$mode:$profile" in
  targeted:)
    run_common
    run_step "cargo check --all-targets --all-features" "$(timeout_for 600)" /tmp/moo-validate-check.log cargo check --all-targets --all-features
    run_step "cargo test --test daemon_timeline_tests" "$(timeout_for 600)" /tmp/moo-validate-timeline.log cargo test --test daemon_timeline_tests
    run_step "cargo test --test daemon_tests" "$(timeout_for 600)" /tmp/moo-validate-daemon.log cargo test --test daemon_tests
    run_step "cargo test -p moo-domain --lib" "$(timeout_for 600)" /tmp/moo-validate-domain.log cargo test -p moo-domain --lib
    ;;
  phase:timeline)
    run_common
    run_step "cargo test --test daemon_timeline_tests" "$(timeout_for 600)" /tmp/moo-validate-timeline.log cargo test --test daemon_timeline_tests
    run_step "cargo test -p moo-domain --lib timeline" "$(timeout_for 600)" /tmp/moo-validate-domain-timeline.log cargo test -p moo-domain --lib timeline
    ;;
  phase:ipc)
    run_common
    run_step "cargo test --test ipc_contract_governance_tests" "$(timeout_for 600)" /tmp/moo-validate-ipc-contract.log cargo test --test ipc_contract_governance_tests
    run_step "cargo test --test ipc_handlers_modularization_tests" "$(timeout_for 600)" /tmp/moo-validate-ipc-handlers.log cargo test --test ipc_handlers_modularization_tests
    run_step "cargo test --test daemon_timeline_tests" "$(timeout_for 600)" /tmp/moo-validate-timeline.log cargo test --test daemon_timeline_tests
    ;;
  phase:daemon)
    run_common
    run_step "cargo test --test daemon_tests" "$(timeout_for 600)" /tmp/moo-validate-daemon.log cargo test --test daemon_tests
    run_step "cargo test --test daemon_timeline_tests" "$(timeout_for 600)" /tmp/moo-validate-timeline.log cargo test --test daemon_timeline_tests
    ;;
  phase:domain)
    run_common
    run_step "cargo test -p moo-domain --lib" "$(timeout_for 600)" /tmp/moo-validate-domain.log cargo test -p moo-domain --lib
    ;;
  full:)
    run_common
    run_step "cargo check --all-targets --all-features" "$(timeout_for 600)" /tmp/moo-validate-check.log cargo check --all-targets --all-features
    run_step "cargo clippy --all-targets --all-features -- -D warnings" "$(timeout_for 900)" /tmp/moo-validate-clippy.log cargo clippy --all-targets --all-features -- -D warnings
    run_step "cargo test --all-targets --all-features" "$(timeout_for 1800)" /tmp/moo-validate-tests.log cargo test --all-targets --all-features
    ;;
esac

# The common diff check is intentionally last as a final workspace hygiene gate.
run_step "git diff --check" "$(timeout_for 60)" /tmp/moo-validate-diff.log git diff --check

if [[ "$mode" == "full" ]]; then
  final_fingerprint="$(fingerprint)"
  printf '%s\n' "$final_fingerprint" > /tmp/moo-validate-full.fingerprint

  validation_finished_at="$(date +%s)"
  total_duration=$((validation_finished_at - validation_started_at))
  commit="$(git rev-parse HEAD)"
  timestamp="$(date -u +%Y-%m-%dT%H:%M:%SZ)"
  fmt_duration="${STEP_DURATIONS["cargo fmt --all --check"]:-0}"
  check_duration="${STEP_DURATIONS["cargo check --all-targets --all-features"]:-0}"
  clippy_duration="${STEP_DURATIONS["cargo clippy --all-targets --all-features -- -D warnings"]:-0}"
  tests_duration="${STEP_DURATIONS["cargo test --all-targets --all-features"]:-0}"
  diff_duration="${STEP_DURATIONS["git diff --check"]:-0}"
  baseline_line="$timestamp\t$commit\t$cache_state\t$total_duration\t$fmt_duration\t$check_duration\t$clippy_duration\t$tests_duration\t$diff_duration"
  previous_line=""
  if [[ -f "$baseline_history_file" ]]; then
    previous_line="$(awk -F '\\t' -v state="$cache_state" '$3 == state { line=$0 } END { print line }' "$baseline_history_file")"
  fi
  mkdir -p "$(dirname "$baseline_history_file")"
  printf '%b\n' "$baseline_line" >> "$baseline_history_file"
  tail -20 "$baseline_history_file" > "${baseline_history_file}.tmp"
  mv "${baseline_history_file}.tmp" "$baseline_history_file"

  echo ""
  echo "Validation performance baseline ($cache_state cache)"
  if [[ -n "$previous_line" ]]; then
    IFS=$'\t' read -r previous_timestamp previous_commit previous_state previous_total previous_fmt previous_check previous_clippy previous_tests previous_diff <<< "$previous_line"
    echo "Previous baseline: $previous_timestamp commit=${previous_commit:0:12} total=${previous_total}s"
    print_comparison() {
      local label="$1" previous="$2" current="$3" delta percent
      delta=$((current - previous))
      if (( previous == 0 )); then percent="n/a"; else percent=$((delta * 100 / previous)); fi
      printf '%-18s previous: %ss current: %ss delta: %+ss (%s%%)\n' "$label" "$previous" "$current" "$delta" "$percent"
      if [[ "$percent" != "n/a" && "$percent" -gt "$regression_threshold" ]]; then
        echo "[WARNING] Validation regression detected: $label increased by ${percent}%"
        regression_found=1
      fi
    }
    regression_found=0
    print_comparison "total" "$previous_total" "$total_duration"
    print_comparison "fmt" "$previous_fmt" "$fmt_duration"
    print_comparison "check" "$previous_check" "$check_duration"
    print_comparison "clippy" "$previous_clippy" "$clippy_duration"
    print_comparison "workspace tests" "$previous_tests" "$tests_duration"
    print_comparison "git diff" "$previous_diff" "$diff_duration"
    if (( regression_found )); then
      echo "Recommendation: run targeted profiling, for example:"
      echo "  cargo test --test daemon_tests"
      echo "  cargo test --test daemon_timeline_tests"
      echo "  cargo test -- --list"
    fi
  else
    echo "Previous baseline: unavailable for cache state '$cache_state'"
  fi
  echo "History: $(wc -l < "$baseline_history_file") successful measurements retained"
  fastest="$(awk -F '\\t' -v state="$cache_state" '$3 == state { print $4 }' "$baseline_history_file" | sort -n | head -1)"
  median="$(awk -F '\\t' -v state="$cache_state" '$3 == state { print $4 }' "$baseline_history_file" | sort -n | awk '{ values[NR]=$1 } END { if (NR) { if (NR % 2) print values[(NR+1)/2]; else print int((values[NR/2]+values[NR/2+1])/2) } }')"
  echo "Trend ($cache_state): fastest=${fastest:-n/a}s median=${median:-n/a}s latest=${total_duration}s"
fi

echo ""
echo "Validation summary ($mode${profile:+ $profile})"
for result in "${RESULTS[@]}"; do
  IFS='|' read -r label status elapsed <<< "$result"
  printf '%-55s %-8s %s\n' "$label" "$status" "$elapsed"
done
slowest="$(printf '%s\n' "${RESULTS[@]}" | sort -t'|' -k3,3nr | head -3 || true)"
if [[ -n "$slowest" ]]; then
  echo "Slowest steps:"
  rank=1
  while IFS='|' read -r label _ elapsed; do
    printf '%s. %s — %s\n' "$rank" "$label" "$elapsed"
    rank=$((rank + 1))
  done <<< "$slowest"
fi
