#!/usr/bin/env python3
"""Validate benchmark lifecycle JSONL with data-driven profiles."""
from __future__ import annotations
import argparse
import json
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent / "testing"))
from acceptance_lib import load_profile, validate_diagnostics, write_json


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--tui", required=True)
    parser.add_argument("--daemon", required=True)
    parser.add_argument("--profile", required=True)
    parser.add_argument("--output", required=True)
    args = parser.parse_args()
    profile = load_profile(args.profile)
    result = validate_diagnostics(Path(args.tui), Path(args.daemon), profile)
    write_json(Path(args.output), result)
    print(json.dumps(result, indent=2, sort_keys=True))
    return 0 if result["passed"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
