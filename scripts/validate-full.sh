#!/usr/bin/env bash
# Compatibility wrapper: canonical full validation -> validation/validate.sh --full.
# The full mode is the single authoritative pre-completion gate; it runs one
# format check, one strict all-target clippy compile+lint, one cargo-nextest
# full test execution, one doctest run, and git diff --check. Do not stack
# additional full-suite commands on top of it.
set -euo pipefail
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
exec "$SCRIPT_DIR/validation/validate.sh" --full
