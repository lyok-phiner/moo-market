#!/usr/bin/env python3
"""Collect reusable command, git, environment, and diagnostic artifact metadata."""
from __future__ import annotations
import argparse
import json
import os
from pathlib import Path
import subprocess
import sys
import time

sys.path.insert(0, str(Path(__file__).resolve().parent / "testing"))
from acceptance_lib import file_metadata, write_json

ALLOW_ENV = ["MOO_IPC_SOCKET_PATH", "MOO_BENCHMARK_DIAGNOSTIC_PATH", "MOO_BENCHMARK_DAEMON_DIAGNOSTIC_PATH", "MOO_CONFIG_PATH", "TERM"]


def git(args: list[str], cwd: Path) -> str:
    return subprocess.run(["git", *args], cwd=cwd, text=True, capture_output=True, check=True).stdout.strip()


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--artifacts-dir", required=True)
    parser.add_argument("--repo", default=str(Path(__file__).resolve().parents[1]))
    parser.add_argument("--baseline-head")
    parser.add_argument("--command-report")
    parser.add_argument("--validation")
    parser.add_argument("--diagnostic", action="append", default=[])
    parser.add_argument("--process", action="append", default=[])
    parser.add_argument("--socket", action="append", default=[])
    args = parser.parse_args()
    repo = Path(args.repo)
    out = Path(args.artifacts_dir)
    out.mkdir(parents=True, exist_ok=True)
    report = {
        "collected_at_epoch_ms": int(time.time() * 1000),
        "git": {
            "baseline_head": args.baseline_head,
            "final_head": git(["rev-parse", "HEAD"], repo),
            "status": git(["status", "--short"], repo),
        },
        "environment": {key: os.environ[key] for key in ALLOW_ENV if key in os.environ},
        "processes": args.process,
        "sockets": [file_metadata(Path(path)) for path in args.socket],
        "diagnostics": [file_metadata(Path(path)) for path in args.diagnostic],
    }
    for key, raw in (("command_report", args.command_report), ("validation", args.validation)):
        if raw:
            path = Path(raw)
            report[key] = json.loads(path.read_text()) if path.exists() else {"missing": str(path)}
    write_json(out / "artifact-summary.json", report)
    print(json.dumps(report, indent=2, sort_keys=True))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
