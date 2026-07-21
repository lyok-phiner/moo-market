#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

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
timed tests cargo test -q
printf '\nvalidate-full: PASS\n'
