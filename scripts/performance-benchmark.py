#!/usr/bin/env python3
"""Record and compare the governed offline Moo performance benchmark."""
from __future__ import annotations

import argparse
import json
import os
from pathlib import Path
import statistics
import subprocess
import time
import sys

ROOT = Path(__file__).resolve().parents[1]
DEFAULT_BASELINE = ROOT / "docs/performance_baseline.json"


def load(path: Path) -> dict:
    return json.loads(path.read_text(encoding="utf-8"))


def write(path: Path, value: dict) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(value, indent=2, sort_keys=True) + "\n", encoding="utf-8")


def build_release() -> None:
    subprocess.run(
        ["cargo", "build", "--release", "--example", "performance_baseline", "--locked"],
        cwd=ROOT,
        check=True,
    )


def run_once(binary: Path) -> dict:
    started = time.monotonic()
    process = subprocess.Popen([str(binary)], cwd=ROOT, text=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    peak_rss_kb = 0
    while process.poll() is None:
        status = Path(f"/proc/{process.pid}/status")
        if status.is_file():
            for line in status.read_text(encoding="utf-8").splitlines():
                if line.startswith("VmHWM:") or line.startswith("VmRSS:"):
                    peak_rss_kb = max(peak_rss_kb, int(line.split()[1]))
        time.sleep(0.001)
    stdout, stderr = process.communicate()
    if process.returncode != 0:
        raise RuntimeError(f"benchmark failed: {stderr}")
    output = json.loads(stdout)
    output["process"] = {
        "cpu_ms": round((time.monotonic() - started) * 1000, 3),
        "max_rss_kb": peak_rss_kb,
    }
    return output


def collect(runs: int, *, skip_build: bool = False) -> dict:
    binary = Path(
        os.environ.get(
            "MOO_PERFORMANCE_BENCHMARK_BINARY",
            ROOT / "target/release/examples/performance_baseline",
        )
    )
    if skip_build:
        if not binary.is_file():
            raise RuntimeError(f"prebuilt benchmark missing: {binary}")
    else:
        build_release()
    samples = [run_once(binary) for _ in range(runs)]
    return {
        "schema_version": 1,
        "profile": "release",
        "target": subprocess.check_output(["rustc", "-vV"], text=True)
        .split("host: ", 1)[1]
        .splitlines()[0],
        "rustc": subprocess.check_output(["rustc", "--version"], text=True).strip(),
        "samples": samples,
        "summary": summarize(samples),
    }


def summarize(samples: list[dict]) -> dict:
    def values(path: tuple[str, ...]) -> list[float]:
        result = []
        for sample in samples:
            value = sample
            for component in path:
                value = value[component]
            result.append(float(value))
        return result

    def summary(path: tuple[str, ...]) -> dict:
        data = values(path)
        return {
            "minimum": min(data),
            "median": statistics.median(data),
            "maximum": max(data),
        }

    render_medians = values(("frame_render", "median"))
    smallest = min(render_medians)
    return {
        "startup_first_frame_us": summary(("startup_first_frame", "maximum")),
        "frame_render_median_us": summary(("frame_render", "median")),
        "frame_render_p95_us": summary(("frame_render", "p95")),
        "frame_render_max_us": summary(("frame_render", "maximum")),
        "frame_run_median_spread_ratio": 0.0 if smallest == 0 else (max(render_medians) - smallest) / smallest,
        "ipc_round_trip_median_ns": summary(("ipc_round_trip_ns", "median")),
        "ipc_round_trip_p95_ns": summary(("ipc_round_trip_ns", "p95")),
        "ipc_round_trip_max_ns": summary(("ipc_round_trip_ns", "maximum")),
        "process_cpu_ms": summary(("process", "cpu_ms")),
        "process_max_rss_kb": summary(("process", "max_rss_kb")),
    }


def gate(candidate: dict, baseline: dict) -> list[str]:
    thresholds = baseline["thresholds"]
    summary = candidate["summary"]
    failures = []
    checks = [
        ("startup first frame p95", summary["startup_first_frame_us"]["maximum"], thresholds["startup_first_frame_p95_us"]),
        ("frame render p95", summary["frame_render_p95_us"]["median"], thresholds["frame_render_p95_us"]),
        ("frame render max", summary["frame_render_max_us"]["maximum"], thresholds["frame_render_max_us"]),
        ("frame run median spread", summary["frame_run_median_spread_ratio"], thresholds["frame_run_median_spread_ratio"]),
        ("IPC p95", summary["ipc_round_trip_p95_ns"]["median"], thresholds["ipc_round_trip_p95_ns"]),
        ("IPC max", summary["ipc_round_trip_max_ns"]["maximum"], thresholds["ipc_round_trip_max_ns"]),
        ("process RSS", summary["process_max_rss_kb"]["maximum"], thresholds["process_max_rss_kb"]),
        ("process CPU", summary["process_cpu_ms"]["median"], thresholds["process_cpu_median_ms"]),
    ]
    for name, actual, maximum in checks:
        if actual > maximum:
            failures.append(f"{name}: {actual} > {maximum}")

    recorded = baseline.get("recorded", {}).get("summary")
    if recorded:
        memory_limit = recorded["process_max_rss_kb"]["median"] * (1 + thresholds["relative_memory_regression_ratio"])
        cpu_limit = recorded["process_cpu_ms"]["median"] * (1 + thresholds["relative_cpu_regression_ratio"])
        if summary["process_max_rss_kb"]["median"] > memory_limit:
            failures.append("process RSS exceeds recorded baseline relative threshold")
        if summary["process_cpu_ms"]["median"] > cpu_limit:
            failures.append("process CPU exceeds recorded baseline relative threshold")
    return failures


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("command", choices=["record", "check"])
    parser.add_argument("--baseline", type=Path, default=DEFAULT_BASELINE)
    parser.add_argument("--output", type=Path)
    parser.add_argument("--runs", type=int, default=5)
    parser.add_argument(
        "--skip-build",
        action="store_true",
        help="reuse a benchmark binary built by the release orchestrator",
    )
    args = parser.parse_args()
    if args.runs < 5:
        parser.error("at least five runs are required")
    candidate = collect(args.runs, skip_build=args.skip_build)
    baseline = load(args.baseline)
    failures = gate(candidate, baseline)
    report = {"passed": not failures, "failures": failures, "candidate": candidate}
    if args.command == "record":
        baseline["recorded"] = {
            "status": "recorded",
            "environment": {"os": os.uname().sysname, "machine": os.uname().machine},
            "summary": candidate["summary"],
            "runs": candidate["samples"],
        }
        write(args.baseline, baseline)
    if args.output:
        write(args.output, report)
    print(json.dumps(report, indent=2, sort_keys=True))
    return 0 if not failures else 1


if __name__ == "__main__":
    raise SystemExit(main())
