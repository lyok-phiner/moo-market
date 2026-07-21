#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

if [[ $# -eq 0 ]]; then
  echo "usage: scripts/validate-phase.sh <test-target-or-filter> [more targets/filters...]" >&2
  exit 2
fi

timed() {
  local name="$1"
  shift
  local start end
  start="$(date +%s%N)"
  printf '\n== %s ==\n' "$name"
  "$@"
  end="$(date +%s%N)"
  printf 'elapsed[%s]=%.3fs\n' "$name" "$((end - start))e-9"
}

timed format cargo fmt --all -- --check
timed check cargo check --all-targets
timed clippy cargo clippy --all-targets --all-features -- -D warnings
for target in "$@"; do
  if [[ "$target" == --test=* ]]; then
    test_target="${target#--test=}"
    timed "test:$test_target" cargo test --test "$test_target"
  else
    timed "filter:$target" cargo test "$target"
  fi
done
printf '\nvalidate-phase: PASS\n'
