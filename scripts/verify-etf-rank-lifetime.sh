#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
CODE_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
BIN="$CODE_DIR/target/debug/moo-tui"

cd "$CODE_DIR"
if [[ "${MOO_DEV_SKIP_BUILD:-0}" != "1" ]]; then
  cargo build -p moo-tui-core --bin moo-tui
fi
[[ -x "$BIN" ]] || { echo "error: debug moo-tui binary not found: $BIN" >&2; exit 1; }

if ! "$BIN" --verify-etf-rank-lifetime; then
  echo "error: deterministic ETF rank lifetime verification failed" >&2
  exit 1
fi
