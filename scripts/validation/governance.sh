#!/usr/bin/env bash
# 000S.30 — standing governance gate (permanent, post-migration).
#
# Freezes the architecture: every registry TOML must parse cleanly and every
# governance suite (capability budgets, module-size budgets, compile-graph
# registry consistency, provenance, IPC contract governance) must pass.
# This gate exists because string-scanning governance can miss malformed or
# duplicated TOML (the 000S.28 registry corruption class).
set -euo pipefail

root="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$root"

failures=0

# 1. Registry TOML integrity — every governance registry parses cleanly.
python3 - "$root" <<'PY'
import sys, tomllib, pathlib
root = pathlib.Path(sys.argv[1])
files = sorted(root.glob('docs/**/*.toml')) + sorted(root.glob('docs/*.toml')) \
      + sorted(root.glob('tests/*.toml')) + sorted(root.glob('config/*.toml'))
bad = 0
for f in files:
    try:
        tomllib.loads(f.read_text())
    except Exception as e:
        print(f"TOML integrity FAIL: {f}: {e}")
        bad += 1
if bad:
    print(f"TOML integrity: {bad} registry file(s) failed to parse")
    sys.exit(1)
print(f"TOML integrity: {len(files)} registries parse cleanly")
# 1b. Governance budgets must be frozen at the 000S.31 baseline.
import pathlib as _pl
for _rel in ["docs/architecture/capability_registry.toml",
             "docs/architecture_modularity_registry.toml",
             "docs/performance/incremental_compilation_budget.toml"]:
    _d = tomllib.loads((root / _rel).read_text())
    if _d.get("frozen_at") != "000S.31" or _d.get("baseline_tag") != "architecture-baseline-000S.31":
        print(f"budget freeze FAIL: {_rel} must carry frozen_at=000S.31 baseline_tag=architecture-baseline-000S.31")
        sys.exit(1)
print("budget freeze: capability/module/incremental budgets frozen at 000S.31")
PY
[[ $? -eq 0 ]] || failures=$((failures + 1))

# 2. Governance test suites — capability budgets, module-size budgets,
#    compile-graph registry consistency, provenance, IPC contract governance.
run_suite() {
  local label="$1"; shift
  if cargo nextest run --profile ci "$@" >/tmp/moo-governance-nextest.log 2>&1; then
    echo "governance suite PASS: $label"
  else
    echo "governance suite FAIL: $label"
    cat /tmp/moo-governance-nextest.log
    failures=$((failures + 1))
  fi
}

run_suite "capability-governance (S20-S27)" \
  --test capability_registry_governance_s20 --test capability_registry_governance_s21 \
  --test capability_subscription_governance_s22 --test capability_watchlist_governance_s23 \
  --test capability_market_data_views_governance_s24 --test capability_timeline_governance_s25 \
  --test capability_warm_bootstrap_governance_s26 --test capability_industry_market_governance_s27
run_suite "architecture-governance (module-size, compile-graph, provenance)" \
  --test architecture_refactoring_governance_tests --test architecture_modernization_roadmap_tests \
  --test release_engineering_governance_tests --test domain_model_governance_tests \
  --test governance_line_count_tests --test daemon_tui_boundary_governance_tests
run_suite "ipc-governance (contracts, handlers, session, no-hardcoding)" \
  --test ipc_contract_governance_tests --test ipc_handlers_modularization_tests \
  --test daemon_no_hardcoding_tests --test test_infrastructure_governance_tests

if [[ "$failures" -gt 0 ]]; then
  echo "GOVERNANCE_RESULT FAIL $failures"
  exit 1
fi
echo "GOVERNANCE_RESULT PASS 0"
