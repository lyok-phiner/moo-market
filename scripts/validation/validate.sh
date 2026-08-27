#!/usr/bin/env bash
# 000S.9 / 000S.11 — explicit validation modes.
#
#   scripts/validate.sh --focused <scope>   during development
#   scripts/validate.sh --full-fast         local completion (offline, deterministic)
#   scripts/validate.sh --full              phase completion (full-fast + extended)
#   scripts/validate.sh --acceptance        real OpenD/TUI/soak (never default)
#   scripts/validate.sh --ci                deterministic CI
#   scripts/validate.sh --plan|--explain|--timings|--full --dry-run   tooling
#
# Legacy positional modes (targeted|phase <profile>|full) remain available for
# compatibility.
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
  scripts/validate.sh --full-fast         local completion (offline deterministic)
  scripts/validate.sh --full              phase completion (full-fast + extended)
  scripts/validate.sh --acceptance        real OpenD/TUI/soak acceptance (explicit)
  scripts/validate.sh --ci                deterministic CI validation
  scripts/validate.sh --governance         standing governance gate (registries + budgets + provenance)
  scripts/validate.sh --dashboard          regression dashboard vs the frozen 000S.31 baseline
  scripts/validate.sh --plan              print the command plan for each mode
  scripts/validate.sh --explain           print the coverage matrix
  scripts/validate.sh --timings           print the last run's step timings
  scripts/validate.sh <mode> --dry-run    print exact commands without running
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
  --full-fast) mode="full_fast" ;;
  --full) mode="full" ;;
  --acceptance) mode="acceptance" ;;
  --ci) mode="ci" ;;
  --governance) mode="governance" ;;
  --dashboard) mode="dashboard" ;;
  --plan) mode="plan" ;;
  --explain) mode="explain" ;;
  --timings) mode="timings" ;;
  targeted|phase|full)
    mode="legacy-${1}"
    legacy_profile="${2:-}"
    ;;
  *) usage ;;
esac
dry_run=0
for arg in "$@"; do
  if [[ "$arg" == "--dry-run" ]]; then dry_run=1; fi
done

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
    record_timing "$label" "$elapsed" "$status"
    return 124
  elif [[ "$status" -ne 0 ]]; then
    echo "[FAIL] $label (${elapsed}s, exit $status)"
    echo "complete log: $log_file"
    tail -50 "$log_file" || true
    RESULTS+=("$label|FAIL|${elapsed}s|$status")
    record_timing "$label" "$elapsed" "$status"
    return "$status"
  fi
  echo "[PASS] $label (${elapsed}s)"
  RESULTS+=("$label|PASS|${elapsed}s|0")
  STEP_DURATIONS["$label"]="$elapsed"
  record_timing "$label" "$elapsed" 0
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
  # 000S.13: scopes owning a dedicated package also run that package's tests.
  case "$scope" in
    tui|rs1m) nextest_args=(-p moo-tui-core --lib -p moo "${nextest_args[@]}") ;;
    domain) nextest_args=(-p moo-domain "${nextest_args[@]}") ;;
    capability_subscription) nextest_args=(-p moo-subscription-runtime --lib -p moo "${nextest_args[@]}") ;;
    capability_watchlist) nextest_args=(-p moo-daemon-core --lib -p moo "${nextest_args[@]}") ;;
    capability_market_data_views) nextest_args=(-p moo-market-data-service --lib -p moo "${nextest_args[@]}") ;;
    capability_timeline) nextest_args=(-p moo-market-data-service --lib -p moo "${nextest_args[@]}") ;;
    capability_warm_bootstrap) nextest_args=(-p moo-daemon-core --lib -p moo "${nextest_args[@]}") ;;
    capability_industry_market) nextest_args=(-p moo-daemon-core --lib -p moo "${nextest_args[@]}") ;;
    daemon|lifecycle|market_data_service) nextest_args=("${nextest_args[@]}") ;;
  esac
  run_step "cargo nextest run ${nextest_args[*]}" "$(timeout_for 1200)" /tmp/moo-validate-nextest.log cargo nextest run "${nextest_args[@]}"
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
    "cargo nextest run --workspace --profile ci|1800|$ci_log_dir/nextest.log|cargo|nextest|run|--workspace|--profile|ci"
    "cargo test --doc|900|$ci_log_dir/doc.log|cargo|test|--doc"
    "governance gate (registry integrity + budgets + provenance)|900|$ci_log_dir/governance.log|bash|$root/scripts/validation/governance.sh"
    "regression dashboard (vs 000S.31 baseline)|300|$ci_log_dir/dashboard.log|bash|$root/scripts/validation/regression_dashboard.sh"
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

# ---- S11 canonical checkout guard ----
# The canonical root is derived dynamically from `git rev-parse
# --show-toplevel` so the guard is machine-independent: it pins whatever
# checkout is actually being validated, then enforces primary-worktree,
# cwd == root, and canonical target/ rules inside that checkout.
guard_canonical_checkout() {
  if [[ "${MOO_VALIDATION_ALLOW_NONCANONICAL:-0}" == "1" ]]; then
    echo "[GUARD] non-canonical checkout allowed by MOO_VALIDATION_ALLOW_NONCANONICAL=1"
    return 0
  fi
  local physical toplevel primary
  physical="$(pwd -P)"
  toplevel="$(git rev-parse --show-toplevel 2>/dev/null || true)"
  if [[ -z "$toplevel" ]]; then
    echo "[GUARD] FAIL: not inside a git repository checkout (cwd: $physical)" >&2
    return 2
  fi
  if [[ "$physical" != "$toplevel" ]]; then
    echo "[GUARD] FAIL: validation must run in the checkout root $toplevel (cwd: $physical)" >&2
    return 2
  fi
  primary="$(git worktree list --porcelain 2>/dev/null | awk 'NR==1{print $2}')"
  if [[ "$primary" != "$toplevel" ]]; then
    echo "[GUARD] FAIL: primary worktree is $primary, expected $toplevel" >&2
    return 2
  fi
  if [[ -n "${CARGO_TARGET_DIR:-}" ]]; then
    echo "[GUARD] FAIL: CARGO_TARGET_DIR is set ($CARGO_TARGET_DIR); canonical target/ must be used" >&2
    return 2
  fi
  echo "[GUARD] PASS: canonical checkout $toplevel (primary worktree, canonical target/)"
}

# ---- S11 step-timing persistence ----
TIMINGS_FILE="${MOO_VALIDATION_TIMINGS_FILE:-/tmp/moo-validate-last.tsv}"
record_timing() {
  local label="$1" elapsed="$2" exit_code="$3"
  local started_at finished_at
  started_at="$(date +%s)"
  finished_at="$((started_at + elapsed))"
  printf '%s\t%s\t%s\t%s\t%s\n' "$label" "$started_at" "$finished_at" "$elapsed" "$exit_code" >> "$TIMINGS_FILE"
}
export -f record_timing >/dev/null 2>&1 || true

# ---- S11 full-fast / acceptance / tooling ----
record_mode_wall() {
  local mode="$1" start="$2" end="$3"
  # 5-field TSV (label/start/end/elapsed/exit), matching run_step's format.
  printf 'mode_%s\t%s\t%s\t%s\t0\n' "$mode" "$start" "$end" "$((end - start))" >> "$TIMINGS_FILE"
}

run_full_fast() {
  local _ff_start; _ff_start="$(date +%s)"
  run_step "cargo fmt --all --check" "$(timeout_for 120)" /tmp/moo-validate-fmt.log cargo fmt --all --check
  # Strict all-target all-features clippy is the single compile+lint gate
  # (workspace declares no features). It compiles every target in check mode.
  run_step "cargo clippy --all-targets --all-features -- -D warnings" "$(timeout_for 900)" /tmp/moo-validate-clippy.log cargo clippy --all-targets --all-features -- -D warnings
  # cargo-nextest is the authoritative offline full test runner (parallel).
  run_step "cargo nextest run --workspace" "$(timeout_for 1800)" /tmp/moo-validate-nextest.log cargo nextest run --workspace
  # Doctests are uniquely executed by cargo test --doc (workspace currently
  # contains 0 doctests; retained as the documented guarantee owner).
  run_step "cargo test --doc" "$(timeout_for 900)" /tmp/moo-validate-doc.log cargo test --doc
  run_step "git diff --check" "$(timeout_for 60)" /tmp/moo-validate-diff.log git diff --check
  record_mode_wall "full_fast" "$_ff_start" "$(date +%s)"
}

run_acceptance() {
  echo "[ACCEPTANCE] real OpenD/TUI/soak acceptance is explicit and never runs in default validation"
  if [[ ! -x "$root/scripts/validation/acceptance.sh" ]]; then
    echo "[ACCEPTANCE] FAIL: scripts/validation/acceptance.sh is required for --acceptance" >&2
    return 2
  fi
  "$root/scripts/validation/acceptance.sh"
}

print_plan() {
  local mode_plan="$1"
  echo "== validation plan: $mode_plan =="
  echo "target_dir=$(pwd -P)/target"
  echo "features=default (workspace declares none; --all-features == default)"
  echo "parallelism=parallel (nextest), cargo jobs=$(nproc)"
  echo "fingerprint_env: CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-<unset>} RUSTFLAGS=${RUSTFLAGS:-<unset>} RUSTC_WRAPPER=${RUSTC_WRAPPER:-<unset>} RUSTDOCFLAGS=${RUSTDOCFLAGS:-<unset>} CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS:-<unset>} CARGO_INCREMENTAL=${CARGO_INCREMENTAL:-<unset>} CARGO_HOME=${CARGO_HOME:-<unset>} RUSTUP_TOOLCHAIN=${RUSTUP_TOOLCHAIN:-<unset>}"
  case "$mode_plan" in
    focused) echo "commands: cargo fmt --all --check; cargo check; cargo nextest run <scope>; git diff --check" ;;
    full_fast) echo "commands: cargo fmt --all --check; cargo clippy --all-targets --all-features -- -D warnings; cargo nextest run; cargo test --doc; git diff --check" ;;
    full) echo "commands: cargo fmt --all --check; cargo clippy --all-targets --all-features -- -D warnings; cargo nextest run; cargo test --doc; git diff --check; fixture json integrity (check_fixtures.py); slow-test report; checkout guard" ;;
    acceptance) echo "commands: scripts/validation/acceptance.sh (real OpenD/TUI/soak/lifecycle)" ;;
    ci) echo "commands: full-fast steps with VALIDATE_STEP machine output, bounded timeouts, MOO_VALIDATION_CI_LOG_DIR logs" ;;
  esac
}

print_explain() {
  echo "== validation coverage matrix (000S.11) =="
  echo "guarantee|mode|command|requires network|requires daemon|parallel"
  echo "formatting|full-fast|cargo fmt --all --check|no|no|yes"
  echo "compilation+zero warnings|full-fast|cargo clippy --all-targets --all-features -- -D warnings|no|no|yes"
  echo "unit+integration+governance tests|full-fast|cargo nextest run|no|no|yes"
  echo "doctests|full-fast|cargo test --doc|no|no|no"
  echo "git diff hygiene|full-fast|git diff --check|no|no|yes"
  echo "fixture integrity|full|check_fixtures.py|no|no|yes"
  echo "checkout guard|full|guard_canonical_checkout|no|no|yes"
  echo "slow-test report|full|timings file + nextest log|no|no|yes"
  echo "real OpenD/TUI/soak|acceptance|scripts/validation/acceptance.sh|yes|yes|no"
}

print_timings() {
  echo "== last validation step timings: $TIMINGS_FILE =="
  if [[ ! -f "$TIMINGS_FILE" ]]; then
    echo "no recorded timings yet (run --full-fast or --full first)"
    return 0
  fi
  awk -F '\t' '{ printf "%-55s start=%s end=%s elapsed=%ss exit=%s\n", $1, $2, $3, $4, $5 }' "$TIMINGS_FILE"
}

# ---- legacy modes (unchanged behavior) ----
run_common() {
  run_step "cargo fmt --all --check" "$(timeout_for 120)" /tmp/moo-validate-fmt.log cargo fmt --all --check
}

if [[ "$dry_run" == "1" ]]; then
  if [[ "$mode" == "focused" ]]; then
    resolve_scope "$scope" || exit $?
    echo "== focused plan: scope=$scope =="
    echo "selected packages (000S.13 scope mapping):"
    python3 - "$root" "$scope" <<'PYEOF'
import json, subprocess, sys
root, scope = sys.argv[1], sys.argv[2]
meta = json.loads(subprocess.check_output(["cargo","metadata","--format-version","1"], cwd=root))
pkgs = {p["name"] for p in meta["packages"]}
# 000S.13: scopes map to the smallest owning package.
mapping = {
    "tui": ["moo-tui-core", "moo", "moo-domain"],
    "rs1m": ["moo-tui-core", "moo", "moo-domain"],
    "daemon": ["moo", "moo-domain", "moo-daemon-models"],
    "lifecycle": ["moo"],
    "domain": ["moo-domain", "moo"],
    "market_data_service": ["moo"],
    "ipc": ["moo", "moo-ipc-protocol"],
    "governance": ["moo"],
    "capability_subscription": ["moo-subscription-runtime", "moo-daemon-core", "moo"],
    "capability_watchlist": ["moo-daemon-core", "moo"],
    "capability_market_data_views": ["moo-market-data-service", "moo-daemon-core", "moo"],
    "capability_timeline": ["moo-market-data-service", "moo-daemon-core", "moo"],
    "capability_warm_bootstrap": ["moo-daemon-core", "moo"],
    "capability_industry_market": ["moo-daemon-core", "moo"],
}
capability_meta = {
    "capability_subscription": {
        "capability": "SubscriptionControlCapability",
        "handlers": ["handlers_subscriptions.rs", "session.rs (subscribe/remove_subscriber/subscribe_events)", "interest_helpers.rs"],
        "excluded": ["watchlist", "market-data views", "timeline/candles", "warm bootstrap", "industry/breadth", "status", "metrics"],
        "units": 3,
        "relinks": 20,
    },
    "capability_watchlist": {
        "capability": "WatchlistCapability",
        "handlers": ["handlers_watchlist.rs", "handlers_custom_groups.rs"],
        "excluded": ["market-data views (GetSymbolView/GetWatchlistMarketDataView relocated to feed-views)", "subscription", "timeline/candles", "warm bootstrap", "industry/breadth", "status", "metrics"],
        "units": 4,
        "relinks": 20,
    },
    "capability_market_data_views": {
        "capability": "MarketDataViewsCapability",
        "handlers": ["handlers_market_data_views.rs (GetSymbolView, GetWatchlistMarketDataView)"],
        "excluded": ["timeline/candles (GetTimeline*/GetCandlesView/GetOrderBookView/GetTickerView/GetMarketDataView/GetSnapshot stay in feed-views)", "watchlist", "subscription", "warm bootstrap", "industry/breadth", "status", "metrics"],
        "units": 3,
        "relinks": 20,
    },
    "capability_timeline": {
        "capability": "TimelineProviderCapability",
        "handlers": ["handlers_timeline.rs (GetTimelineView/GetTimelineSnapshot/ResyncTimeline, ByKey variants, WatchTimelineByKey/UnwatchTimelineByKey)"],
        "excluded": ["market-data views (GetOrderBookView/GetTickerView/GetCandlesView/GetMarketDataView/GetSnapshot stay in feed-views)", "watchlist", "subscription (lease ops used only for ByKey lifecycle arms)", "warm bootstrap", "industry/breadth", "status", "metrics"],
        "units": 3,
        "relinks": 20,
    },
    "capability_warm_bootstrap": {
        "capability": "WarmBootstrapCapability",
        "handlers": ["handlers_warm_bootstrap.rs (WarmBootstrapPilot)"],
        "excluded": ["watchlist (membership reads via WatchlistCapability injection)", "status (status() via StatusHealthCapability injection)", "industry/breadth", "metrics beyond warm-bootstrap accounting", "timeline/candles (warm-cached views only)"],
        "units": 4,
        "relinks": 20,
    },
    "capability_industry_market": {
        "capability": "IndustryMarketCapability",
        "handlers": ["handlers_us_industry.rs (GetUsIndustryMovers)", "handlers_market_breadth.rs (GetMarketBreadth)"],
        "excluded": ["market-data views", "watchlist", "subscription", "timeline/candles", "warm bootstrap", "status", "metrics"],
        "units": 4,
        "relinks": 20,
    },
}
selected = mapping.get(scope, ["moo"])
for name in selected:
    if name in pkgs:
        print(f"  {name}")
meta = capability_meta.get(scope)
if meta:
    print(f"selected capability: {meta['capability']}")
    print("selected handler cluster:")
    for h in meta["handlers"]:
        print(f"  {h}")
    print("excluded capability clusters:")
    for e in meta["excluded"]:
        print(f"  {e}")
    print(f"expected compile units (packages rebuilt): <= {meta['units']}")
    print(f"expected test binaries relinked: <= {meta['relinks']}")
PYEOF
    echo "selected test targets:"
    for flag in "${TEST_FLAGS[@]}"; do
      [[ "$flag" == "--test" ]] && continue
      echo "  $flag"
    done
    if [[ -n "$NEXTEST_EXPR" ]]; then echo "  (nextest filter: $NEXTEST_EXPR)"; fi
    echo "expected compile fanout: moo lib + selected test binaries (narrow); no workspace-wide rebuild"
    if [[ "$scope" == capability_* ]]; then
        echo "commands:"
        echo "  cargo fmt --all --check"
        echo "  cargo clippy -p moo-subscription-runtime --all-targets -- -D warnings"
        echo "  cargo clippy -p moo-daemon-core --all-targets -- -D warnings"
        echo "  cargo nextest run ${TEST_FLAGS[*]}${NEXTEST_EXPR:+ $NEXTEST_EXPR}"
        echo "  git diff --check"
    else
        echo "commands: cargo fmt --all --check; cargo check; cargo nextest run ${TEST_FLAGS[*]}${NEXTEST_EXPR:+ $NEXTEST_EXPR}; git diff --check"
    fi
    echo "== dry run: no commands executed =="
    exit 0
  fi
  print_plan "$mode"
  echo "== dry run: no commands executed =="
  exit 0
fi

case "$mode" in
  focused) run_focused ;;
  full_fast)
    guard_canonical_checkout || exit $?
    run_full_fast
    ;;
  full)
    guard_canonical_checkout || exit $?
    _full_start="$(date +%s)"
    run_full_fast
    run_step "fixture json integrity" "$(timeout_for 300)" /tmp/moo-validate-fixtures.log python3 "$root/scripts/validation/check_fixtures.py"
    record_mode_wall "full" "$_full_start" "$(date +%s)"
    echo "== slow-test report =="
    echo "step timings persisted to $TIMINGS_FILE; nextest per-test timings are in /tmp/moo-validate-nextest.log"
    ;;
  acceptance) run_acceptance || exit $? ;;
  ci)
    guard_canonical_checkout || exit $?
    run_ci
    ;;
  governance)
    guard_canonical_checkout || exit $?
    bash "$root/scripts/validation/governance.sh"
    ;;
  dashboard)
    guard_canonical_checkout || exit $?
    bash "$root/scripts/validation/regression_dashboard.sh"
    ;;
  plan) print_plan "focused"; print_plan "full_fast"; print_plan "full"; print_plan "acceptance"; print_plan "ci" ;;
  explain) print_explain ;;
  timings) print_timings ;;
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
