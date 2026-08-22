#!/usr/bin/env bash
set -euo pipefail
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$ROOT"
# Dotted method-call form: catches OpenD static READ *calls* (client.xxx() /
# self.xxx()), not fn *definitions*, so service method names and the TUI IPC
# client function definitions are not miscounted.
pattern='\.get_user_security_groups|\.get_user_securities|\.get_watchlist_groups\(|\.get_watchlist_securities'
validation=0
reorder=0
mutation=0
legacy=0
others=0
business_lines=()
while IFS=: read -r file line text; do
  case "$file" in
    crates/moo-daemon-core/src/daemon/static_metadata.rs|\
    crates/moo-daemon-core/src/daemon/service_client.rs|\
    crates/moo-daemon-core/src/daemon/supervised_client.rs|\
    crates/moo-daemon-core/src/daemon/service_watchlist_remote.rs|\
    crates/moo-daemon-core/src/daemon/capabilities.rs|\
    crates/moo-daemon-core/src/daemon/capability_adapters.rs|\
    crates/moo-daemon-core/src/test_support.rs|\
    crates/moo-daemon-core/src/bin/*|\
    *test*|\
    crates/moo-daemon-core/src/ipc/*|\
    crates/moo-daemon-core/tests/*|\
    src/api/*|src/opend/*)
      continue ;;
  esac
  category="OTHER"
  if [[ "$file" == *watchlist_validation* ]]; then
    category="VALIDATION"
  elif [[ "$file" == *service_watchlist_reorder* ]]; then
    category="REORDER"
  elif [[ "$file" == *watchlist_custom_groups* ]]; then
    category="MUTATION"
  elif [[ "$file" == *"/watchlist.rs" ]]; then
    category="LEGACY_BOOTSTRAP"
  fi
  case "$category" in
    VALIDATION) validation=$((validation + 1)) ;;
    REORDER)    reorder=$((reorder + 1)) ;;
    MUTATION)   mutation=$((mutation + 1)) ;;
    LEGACY_BOOTSTRAP) legacy=$((legacy + 1)) ;;
    *)          others=$((others + 1)) ;;
  esac
  business_lines+=("$file:$line: $category $text")
done < <(rg -no "$pattern" crates/moo-daemon-core/src src --glob '*.rs' | while IFS= read -r hit; do f="${hit%%:*}"; rest="${hit#*:}"; l="${rest%%:*}"; t="${rest#*:}"; echo "$f:$l:$t"; done || true)

# BUSINESS_READ = business static READ categories only (validation+reorder+mutation+legacy+other).
business=$((validation + reorder + mutation + legacy + others))

# Legal occurrences reported separately (not counted as business reads).
ipc_client=$(rg -c 'get_watchlist_groups' src/client_watchlist.rs 2>/dev/null || echo 0)

echo "--- business static READ occurrences ---"
for line in "${business_lines[@]:-}"; do
  [ -n "$line" ] && echo "$line"
done
echo "BUSINESS_READ_VALIDATION=$validation"
echo "BUSINESS_READ_REORDER=$reorder"
echo "BUSINESS_READ_MUTATION=$mutation"
echo "BUSINESS_READ_LEGACY_BOOTSTRAP=$legacy"
echo "BUSINESS_READ_OTHER=$others"
echo "BUSINESS_READ=$business"
echo "IPC_CLIENT(legal)=$ipc_client"
if (( business )); then
  exit 1
fi
echo "BUSINESS_READ=0"
