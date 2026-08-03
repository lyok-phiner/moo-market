#!/usr/bin/env bash
# 000S.9 — three explicit validation modes (focused | full | ci).
#
#   scripts/validate.sh --focused <scope>
#   scripts/validate.sh --full
#   scripts/validate.sh --ci
#
# Legacy positional modes (targeted|phase <profile>|full) remain available for
# compatibility. The new modes are the authoritative workflow:
#
#   during development   -> --focused <scope>
#   before phase commit  -> --full            (exactly once, authoritative)
#   CI / release         -> --ci              (deterministic, machine-readable)
#
# Scope resolution (--focused):
#   --test NAME          exact Cargo test target
#   category=CATEGORY    every target in tests/test_category_registry.toml
#                        whose category equals CATEGORY
#   NAME                 every registered target whose path and category
#                        together contain every '_'-separated token of NAME
#                        (for example resident_session_cache, warm_bootstrap,
#                        canonical_minutebar, market_data_service,
#                        ipc_governance, rs1m)
#   expr( ... )          passthrough as a cargo-nextest filter expression
set -o errexit
set -o nounset
set -o pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$root"

base_timeout="${MOO_TEST_TIMEOUT:-}"
timeout_for() {
  local default="$1"
  if [[ -n "$base_timeout" ]]; then echo "$base_timeout"; else echo "$default"; fi
}

usage() {
  cat >&2 <<'EOF'
usage:
  scripts/validate.sh --focused <scope>   focused development validation
  scripts/validate.sh --full              one authoritative full validation
  scripts/validate.sh --ci                deterministic CI validation
  scripts/validate.sh targeted|phase <profile>|full   legacy modes
EOF
  exit 2
}

# ---- mode parsing ----
mode=""
scope=""
legacy_profile=""
case "${1:-}" in
  --focused)
    mode="focused"
    scope="${2:-}"
    if [[ -z "$scope" ]]; then usage; fi
    ;;
  --full) mode="full" ;;
  --ci) mode="ci" ;;
  targeted|phase|full)
    mode="legacy-${1}"
    legacy_profile="${2:-}"
    ;;
  *) usage ;;
esac

RESULTS=()
declare -A STEP_DURATIONS
validation_started_at="$(date +%s)"
run_step() {
  local label="$1" timeout_seconds="$2" log_file="$3"
  shift 3
  local start end elapsed status
  start="$(date +%s)"
  echo "[START] $label"
  set +e
  if ! command -v timeout >/dev/null 2>&1; then
    echo "timeout command is required for bounded validation" >"$log_file"
    status=127
  else
    timeout --signal=TERM --kill-after=10s "${timeout_seconds}s" "$@" >"$log_file" 2>&1
    status=$?
  fi
  set -e
  cat "$log_file"
  end="$(date +%s)"
  elapsed=$((end - start))
  if [[ "$status" -eq 124 || "$status" -eq 137 ]]; then
    echo "[TIMEOUT] $label (${elapsed}s, ${timeout_seconds}s)"
    echo "complete log: $log_file"
    tail -50 "$log_file" || true
    RESULTS+=("$label|FAIL|${elapsed}s|$status")
    return 124
  elif [[ "$status" -ne 0 ]]; then
    echo "[FAIL] $label (${elapsed}s, exit $status)"
    echo "complete log: $log_file"
    tail -50 "$log_file" || true
    RESULTS+=("$label|FAIL|${elapsed}s|$status")
    return "$status"
  fi
  echo "[PASS] $label (${elapsed}s)"
  RESULTS+=("$label|PASS|${elapsed}s|0")
  STEP_DURATIONS["$label"]="$elapsed"
}

fingerprint() {
  {
    git rev-parse HEAD
    git diff --no-ext-diff
    git diff --no-ext-diff --cached
  } | sha256sum | awk '{print $1}'
}

# ---- scope resolution (focused mode) ----
registry="$root/tests/test_category_registry.toml"
list_registry_targets() {
  awk -F'"' '
    /^path = "/ { path=$2 }
    /^category = "/ { if (path != "") { print path "\t" $2 } ; path="" }
  ' "$registry"
}

TEST_FLAGS=()
NEXTEST_EXPR=""
resolve_scope() {
  local target_scope="$1" name cat p c t ok
  if [[ "$target_scope" == --test=* ]]; then
    name="${target_scope#--test=}"
    if find tests -name "$name.rs" -print -quit | grep -q . || grep -q "name = \"$name\"" Cargo.toml; then
      TEST_FLAGS=(--test "$name")
      return 0
    fi
    echo "error: unknown test target '$name'" >&2
    return 2
  fi
  if [[ "$target_scope" == category=* ]]; then
    cat="${target_scope#category=}"
    local matches=()
    while IFS=$'\t' read -r p c; do
      if [[ "${c,,}" == "${cat,,}" ]]; then matches+=("$(basename "${p%.rs}")"); fi
    done < <(list_registry_targets)
    if [[ ${#matches[@]} -eq 0 ]]; then
      echo "error: unknown validation scope '$target_scope' (category '$cat' has no targets)" >&2
      return 2
    fi
    for name in "${matches[@]}"; do TEST_FLAGS+=(--test "$name"); done
    return 0
  fi
  if [[ "$target_scope" == *"("* ]]; then
    NEXTEST_EXPR="$target_scope"
    return 0
  fi
  local IFS='_'
  read -ra tokens <<< "$target_scope"
  local matches=()
  while IFS=$'\t' read -r p c; do
    ok=1
    for t in "${tokens[@]}"; do
      if [[ "$p" != *"$t"* && "${c,,}" != *"${t,,}"* ]]; then ok=0; break; fi
    done
    if [[ "$ok" == 1 ]]; then matches+=("$(basename "${p%.rs}")"); fi
  done < <(list_registry_targets)
  if [[ ${#matches[@]} -eq 0 ]]; then
    echo "error: unknown validation scope '$target_scope' (no registered test target or category matches)" >&2
    return 2
  fi
  for name in "${matches[@]}"; do TEST_FLAGS+=(--test "$name"); done
  return 0
}

# ---- focused mode ----
run_focused() {
  resolve_scope "$scope"
  run_step "cargo fmt --all --check" "$(timeout_for 120)" /tmp/moo-validate-fmt.log cargo fmt --all --check
  # Fast compile/check of the affected workspace crates; the selected test
  # targets are compiled by nextest itself. No workspace-wide clippy or full
  # test run is performed.
  run_step "cargo check" "$(timeout_for 600)" /tmp/moo-validate-check.log cargo check
  local nextest_args=("${TEST_FLAGS[@]}")
  if [[ -n "$NEXTEST_EXPR" ]]; then nextest_args=("$NEXTEST_EXPR"); fi
  run_step "cargo nextest run ${nextest_args[*]}" "$(timeout_for 1200)" /tmp/moo-validate-nextest.log cargo nextest run "${nextest_args[@]}"
  run_step "git diff --check" "$(timeout_for 60)" /tmp/moo-validate-diff.log git diff --check
}

# ---- full mode (authoritative, one full test execution) ----
run_full() {
  run_step "cargo fmt --all --check" "$(timeout_for 120)" /tmp/moo-validate-fmt.log cargo fmt --all --check
  # Strict all-target all-feature clippy is the single compilation + lint gate:
  # the workspace declares no features, so --all-features compiles every target
  # and fails on any compile error or warning. This subsumes a separate
  # `cargo check --all-targets` and avoids a duplicated workspace compile.
  run_step "cargo clippy --all-targets --all-features -- -D warnings" "$(timeout_for 900)" /tmp/moo-validate-clippy.log cargo clippy --all-targets --all-features -- -D warnings
  # cargo-nextest is the authoritative full test runner: it executes every
  # unit and integration target (including governance) in parallel.
  run_step "cargo nextest run" "$(timeout_for 1800)" /tmp/moo-validate-nextest.log cargo nextest run
  # Doctests are uniquely executed by cargo test --doc; nextest does not run them.
  run_step "cargo test --doc" "$(timeout_for 900)" /tmp/moo-validate-doc.log cargo test --doc
  run_step "git diff --check" "$(timeout_for 60)" /tmp/moo-validate-diff.log git diff --check
}

# ---- ci mode (deterministic, machine-readable, bounded) ----
ci_log_dir="${MOO_VALIDATION_CI_LOG_DIR:-/tmp/moo-ci-validate}"
ci_continue="${MOO_VALIDATION_CI_CONTINUE:-1}"
run_ci_step() {
  local label="$1" timeout_seconds="$2" log_file="$3"
  shift 3
  local start end elapsed status
  start="$(date +%s)"
  echo "VALIDATE_STEP	start	$label	$start"
  set +e
  timeout --signal=TERM --kill-after=10s "${timeout_seconds}s" "$@" >"$log_file" 2>&1
  status=$?
  set -e
  end="$(date +%s)"
  elapsed=$((end - start))
  if [[ "$status" -eq 124 || "$status" -eq 137 ]]; then
    echo "VALIDATE_STEP	timeout	$label	$elapsed	$status"
  elif [[ "$status" -eq 0 ]]; then
    echo "VALIDATE_STEP	pass	$label	$elapsed	0"
  else
    echo "VALIDATE_STEP	fail	$label	$elapsed	$status"
  fi
  cat "$log_file"
  return "$status"
}

run_ci() {
  mkdir -p "$ci_log_dir"
  local first_failure=0 status
  local steps=(
    "cargo fmt --all --check|120|$ci_log_dir/fmt.log|cargo|fmt|--all|--check"
    "cargo clippy --all-targets --all-features -- -D warnings|900|$ci_log_dir/clippy.log|cargo|clippy|--all-targets|--all-features|--|-D|warnings"
    "cargo nextest run --profile ci|1800|$ci_log_dir/nextest.log|cargo|nextest|run|--profile|ci"
    "cargo test --doc|900|$ci_log_dir/doc.log|cargo|test|--doc"
    "fixture json integrity|300|$ci_log_dir/fixtures.log|python3|$root/scripts/validation/check_fixtures.py"
    "git diff --check|60|$ci_log_dir/diff.log|git|diff|--check"
  )
  local step
  for step in "${steps[@]}"; do
    local IFS='|'
    read -r label timeout_seconds log_file rest <<< "$step"
    local args=()
    read -r -a args <<< "$rest"
    if run_ci_step "$label" "$timeout_seconds" "$log_file" "${args[@]}"; then
      :
    else
      status=$?
      if [[ "$first_failure" -eq 0 ]]; then first_failure="$status"; fi
      if [[ "$ci_continue" != "1" ]]; then
        echo "VALIDATE_RESULT	FAIL	$first_failure	blocking"
        exit "$first_failure"
      fi
    fi
  done
  local validation_finished_at
  validation_finished_at="$(date +%s)"
  if [[ "$first_failure" -eq 0 ]]; then
    echo "VALIDATE_RESULT	PASS	0	$((validation_finished_at - validation_started_at))"
  else
    echo "VALIDATE_RESULT	FAIL	$first_failure	$((validation_finished_at - validation_started_at))"
  fi
  exit "$first_failure"
}

# ---- legacy modes (unchanged behavior) ----
run_common() {
  run_step "cargo fmt --all --check" "$(timeout_for 120)" /tmp/moo-validate-fmt.log cargo fmt --all --check
}

case "$mode" in
  focused) run_focused ;;
  full) run_full ;;
  ci) run_ci ;;
esac

if [[ "$mode" == "legacy-full" ]]; then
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

if [[ "$mode" == "legacy-full" ]]; then
  run_common
  run_step "cargo check --all-targets --all-features" "$(timeout_for 600)" /tmp/moo-validate-check.log cargo check --all-targets --all-features
  run_step "cargo clippy --all-targets --all-features -- -D warnings" "$(timeout_for 900)" /tmp/moo-validate-clippy.log cargo clippy --all-targets --all-features -- -D warnings
  run_step "cargo test --all-targets --all-features" "$(timeout_for 1800)" /tmp/moo-validate-tests.log cargo test --all-targets --all-features
  run_step "git diff --check" "$(timeout_for 60)" /tmp/moo-validate-diff.log git diff --check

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
elif [[ "$mode" == "legacy-targeted" ]]; then
  run_common
  run_step "cargo check --all-targets --all-features" "$(timeout_for 600)" /tmp/moo-validate-check.log cargo check --all-targets --all-features
  run_step "cargo test --test daemon_timeline_tests" "$(timeout_for 600)" /tmp/moo-validate-timeline.log cargo test --test daemon_timeline_tests
  run_step "cargo test --test daemon_tests" "$(timeout_for 600)" /tmp/moo-validate-daemon.log cargo test --test daemon_tests
  run_step "cargo test -p moo-domain --lib" "$(timeout_for 600)" /tmp/moo-validate-domain.log cargo test -p moo-domain --lib
elif [[ "$mode" == "legacy-phase" ]]; then
  run_common
  case "${legacy_profile}" in
    timeline)
      run_step "cargo test --test daemon_timeline_tests" "$(timeout_for 600)" /tmp/moo-validate-timeline.log cargo test --test daemon_timeline_tests
      run_step "cargo test -p moo-domain --lib timeline" "$(timeout_for 600)" /tmp/moo-validate-domain-timeline.log cargo test -p moo-domain --lib timeline
      ;;
    ipc)
      run_step "cargo test --test ipc_contract_governance_tests" "$(timeout_for 600)" /tmp/moo-validate-ipc-contract.log cargo test --test ipc_contract_governance_tests
      run_step "cargo test --test ipc_handlers_modularization_tests" "$(timeout_for 600)" /tmp/moo-validate-ipc-handlers.log cargo test --test ipc_handlers_modularization_tests
      run_step "cargo test --test daemon_timeline_tests" "$(timeout_for 600)" /tmp/moo-validate-timeline.log cargo test --test daemon_timeline_tests
      ;;
    daemon)
      run_step "cargo test --test daemon_tests" "$(timeout_for 600)" /tmp/moo-validate-daemon.log cargo test --test daemon_tests
      run_step "cargo test --test daemon_timeline_tests" "$(timeout_for 600)" /tmp/moo-validate-timeline.log cargo test --test daemon_timeline_tests
      ;;
    domain)
      run_step "cargo test -p moo-domain --lib" "$(timeout_for 600)" /tmp/moo-validate-domain.log cargo test -p moo-domain --lib
      ;;
    *)
      echo "usage: $0 phase <timeline|ipc|daemon|domain>" >&2
      exit 2
      ;;
  esac
fi

echo ""
echo "Validation summary ($mode${scope:+ $scope})"
for result in "${RESULTS[@]}"; do
  IFS='|' read -r label status elapsed exit_code <<< "$result"
  printf '%-55s %-8s %s (exit %s)\n' "$label" "$status" "$elapsed" "$exit_code"
done
slowest="$(printf '%s\n' "${RESULTS[@]}" | sort -t'|' -k3,3nr | head -3 || true)"
if [[ -n "$slowest" ]]; then
  echo "Slowest steps:"
  rank=1
  while IFS='|' read -r label _ elapsed _; do
    printf '%s. %s — %s\n' "$rank" "$label" "$elapsed"
    rank=$((rank + 1))
  done <<< "$slowest"
fi
