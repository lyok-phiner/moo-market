#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

if [[ $# -eq 0 ]]; then
  set -- 'cargo fmt --all -- --check' 'cargo check --all-targets' 'cargo clippy --all-targets --all-features -- -D warnings' 'cargo test --no-run' 'cargo test -q'
fi

for command in "$@"; do
  start="$(date +%s%N)"
  printf '\n== %s ==\n' "$command"
  bash -lc "$command"
  end="$(date +%s%N)"
  printf 'elapsed=%.3fs\n' "$((end - start))e-9"
done
