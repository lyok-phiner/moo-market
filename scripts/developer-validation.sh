#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
TIER="${1:-developer}"
if [[ $# -gt 0 ]]; then
  shift
fi

PROFILE_ARGS=()
case "$TIER" in
  developer)
    PURPOSE="fast local coding feedback"
    NEXT_ACTION="fix the first failing stage and rerun: scripts/developer-validation.sh developer"
    PROFILE_ARGS+=(--allow-dirty)
    ;;
  pre-merge)
    PURPOSE="integration confidence with the complete regression and governance suite"
    NEXT_ACTION="fix the first failing stage and rerun: scripts/developer-validation.sh pre-merge"
    PROFILE_ARGS+=(--allow-dirty)
    ;;
  release)
    PURPOSE="production artifact assurance; run from a clean committed worktree"
    NEXT_ACTION="fix the first failing release stage and rerun the complete release tier"
    ;;
  *)
    echo "developer-validation: unknown tier '$TIER'; choose developer, pre-merge, or release" >&2
    exit 2
    ;;
esac

echo "developer-validation: tier=$TIER purpose=$PURPOSE" >&2
if ! python3 "$SCRIPT_DIR/release-check.py" --validation-profile "$TIER" "${PROFILE_ARGS[@]}" "$@"; then
  echo "developer-validation: tier=$TIER failed; next_action=$NEXT_ACTION" >&2
  exit 1
fi

case "$TIER" in
  developer)
    echo "developer-validation: tier=developer passed; next_action=run scripts/developer-validation.sh pre-merge before review or integration" >&2
    ;;
  pre-merge)
    echo "developer-validation: tier=pre-merge passed; next_action=run the release tier only for final production artifact assurance" >&2
    ;;
  release)
    echo "developer-validation: tier=release passed; next_action=retain the JSON report, package, checksums, and matching identities" >&2
    ;;
esac
