#!/usr/bin/env bash
set -euo pipefail

# Reproducible Phase-009 build evidence. Run from the crate root.
# This intentionally does not run cargo clean. Python's monotonic clock is used
# because GNU /usr/bin/time is not available in every development image.

runs="${1:-3}"
mkdir -p target/phase009-timings

printf 'rustc: '; rustc --version
printf 'cargo: '; cargo --version
printf 'target: %s\n' "$(pwd)/target"

measure() {
  local output="$1"
  shift
  python3 - "$output" "$@" <<'PY'
import subprocess, sys, time
output, *command = sys.argv[1:]
started = time.monotonic()
result = subprocess.run(command)
with open(output, "w", encoding="utf-8") as handle:
    handle.write(f"{time.monotonic() - started:.3f}\n")
raise SystemExit(result.returncode)
PY
}

for i in $(seq 1 "$runs"); do
  measure "target/phase009-timings/no-run-$i.seconds" cargo test --no-run
  measure "target/phase009-timings/test-$i.seconds" cargo test || true
done

cargo test -vv --no-run 2>target/phase009-timings/verbose-no-run.log
cargo test --no-run --timings

printf '\nno-run seconds:\n'
cat target/phase009-timings/no-run-*.seconds
printf '\nfull-test seconds:\n'
cat target/phase009-timings/test-*.seconds
