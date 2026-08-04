#!/usr/bin/env bash
# 000S.31 — CI regression dashboard.
#
# Compares the last validation run's step timings against the frozen release
# baseline (docs/performance/release_baseline_000S.31.toml). A step at or
# above warn_multiplier x baseline is reported as WARN; at or above
# fail_multiplier x baseline the gate FAILS. All values are real measurements.
set -euo pipefail

root="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$root"

baseline_file="docs/performance/release_baseline_000S.31.toml"
timings_file="${MOO_VALIDATION_TIMINGS_FILE:-/tmp/moo-validate-last.tsv}"
warn_mult=1.5
fail_mult=2.5

if [[ ! -f "$timings_file" ]]; then
  echo "REG_DASHBOARD SKIP: no timings file at $timings_file (run --full-fast first)"
  exit 0
fi

python3 - "$baseline_file" "$timings_file" "$warn_mult" "$fail_mult" <<'PY'
import sys, tomllib, pathlib
baseline_file, timings_file, warn_mult, fail_mult = sys.argv[1], sys.argv[2], float(sys.argv[3]), float(sys.argv[4])
base = tomllib.loads(pathlib.Path(baseline_file).read_text())
expect = {
    "full_fast": base["validation"]["full_fast_warm_seconds"],
    "full": base["validation"]["full_warm_seconds"],
}
# last occurrence per label in the timings TSV
last = {}
for line in pathlib.Path(timings_file).read_text().splitlines():
    parts = line.split("\t")
    if len(parts) < 5:
        continue
    label, started, finished, elapsed, exit_code = parts[0], parts[1], parts[2], parts[3], parts[4]
    try:
        elapsed_s = int(elapsed)
    except ValueError:
        continue
    last[label] = elapsed_s

def find_mode_wall(mode):
    # the most recent 'mode_<mode>\t...' entry
    result = None
    for m, elapsed in mode_rows:
        if m == mode:
            result = elapsed
    return result

def find_step(pattern):
    for label, elapsed in last.items():
        if label.startswith(pattern) or pattern in label:
            return elapsed
    return None

mode_rows = []
for line in pathlib.Path(timings_file).read_text().splitlines():
    parts = line.split("\t")
    if len(parts) >= 5 and parts[0].startswith("mode_"):
        mode_rows.append((parts[0][5:], int(parts[3])))

failures = 0
print("REG_DASHBOARD  baseline=%s" % pathlib.Path(baseline_file).name)
for key, baseline_s in expect.items():
    elapsed = find_mode_wall(key)
    if elapsed is None:
        print(f"REG_DASHBOARD  {key}: no mode wall in timings (need --full-fast/--full run)")
        continue
    ratio = elapsed / baseline_s if baseline_s else 0
    verdict = "PASS" if ratio < warn_mult else ("WARN" if ratio < fail_mult else "FAIL")
    print(f"REG_DASHBOARD  {key}: step={elapsed}s baseline={baseline_s}s ratio={ratio:.2f} {verdict}")
    if verdict == "FAIL":
        failures += 1
if failures:
    print(f"REG_DASHBOARD RESULT FAIL {failures}")
    sys.exit(1)
print("REG_DASHBOARD RESULT PASS 0")
PY
