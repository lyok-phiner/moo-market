#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

run_case() {
  local name="$1"
  shift
  local start end
  start="$(date +%s%N)"
  printf '\n== %s ==\n' "$name"
  "$@"
  end="$(date +%s%N)"
  printf 'elapsed[%s]=%.3fs\n' "$name" "$((end - start))e-9"
}

run_case incremental-check env CARGO_INCREMENTAL=1 cargo check --all-targets
run_case incremental-test env CARGO_INCREMENTAL=1 cargo test --no-run
printf '\nincremental-profile: PASS\n'
