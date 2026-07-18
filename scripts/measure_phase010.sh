#!/usr/bin/env bash
set -euo pipefail

# Runtime/build baseline helper. No cargo clean and no external profiler needed.
pid="${1:-}"
mkdir -p target/phase010-baseline

{
  echo "rustc=$(rustc --version)"
  echo "cargo=$(cargo --version)"
  echo "target_dir=$(pwd)/target"
  echo "cpu_count=$(getconf _NPROCESSORS_ONLN 2>/dev/null || echo unknown)"
  if [[ -r /proc/meminfo ]]; then
    grep -E '^(MemTotal|MemAvailable):' /proc/meminfo
  fi
} | tee target/phase010-baseline/environment.txt

if [[ -n "$pid" && -r "/proc/$pid/status" ]]; then
  grep -E '^(Name|State|Threads|VmPeak|VmSize|VmRSS|VmHWM):' "/proc/$pid/status" \
    | tee target/phase010-baseline/process-memory.txt
  ps -p "$pid" -o pid,etimes,%cpu,%mem,rss,vsz,nlwp,comm \
    | tee target/phase010-baseline/process-cpu.txt
fi

measure() {
  local name="$1"
  shift
  python3 - "$name" "$@" <<'PY'
import subprocess, sys, time
name, *command = sys.argv[1:]
started = time.monotonic()
result = subprocess.run(command)
elapsed = time.monotonic() - started
with open(f"target/phase010-baseline/{name}.seconds", "a", encoding="utf-8") as handle:
    handle.write(f"{elapsed:.3f}\n")
raise SystemExit(result.returncode)
PY
}

for _ in 1 2 3; do
  measure render-governance cargo test --test runtime_performance_governance_tests representative_frame_render_stays_within_regression_budget
  measure no-run cargo test --no-run
  measure architecture cargo test --test tui_architecture_tests
 done

printf '\nRecorded samples:\n'
for file in target/phase010-baseline/*.seconds; do
  printf '%s: ' "$(basename "$file")"
  paste -sd, "$file"
done
