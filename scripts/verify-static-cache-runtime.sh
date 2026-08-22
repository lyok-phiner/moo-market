#!/usr/bin/env bash
set -euo pipefail
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd); cd "$ROOT"
MODE=${1:---cold}; ARTIFACT="${MOO_VERIFY_ARTIFACT_ROOT:-/tmp}/moo-static-cache-$(date +%Y%m%d-%H%M%S)"; mkdir -p "$ARTIFACT"
CACHE="${MOO_STATIC_CACHE_PATH:-data/static-metadata.json}"
cargo build -p moo-daemon-core --bin moo-daemon >/dev/null
[[ "$MODE" != "--cold" ]] || rm -f "$CACHE"
if [[ "$MODE" == "--cold" ]]; then
  target/debug/moo-daemon verify-static-cache | tee "$ARTIFACT/verify.log"
else
  target/debug/moo-daemon verify-static-cache | tee "$ARTIFACT/verify.log"
fi
cp "$ARTIFACT/verify.log" "$ARTIFACT/summary.txt"
printf 'artifact=%s\ncache=%s\n' "$ARTIFACT" "$CACHE"
