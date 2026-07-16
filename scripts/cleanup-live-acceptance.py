#!/usr/bin/env python3
"""Clean only resources recorded in a live-acceptance ownership file."""
from __future__ import annotations
import argparse
import json
import os
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent / "testing"))
from acceptance_lib import terminate_process_group


def owned_path(path: Path, owner: dict) -> bool:
    return str(path) in owner.get("owned_files", [])


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--ownership", required=True)
    parser.add_argument("--grace", type=float, default=5.0)
    parser.add_argument("--emergency", action="store_true", help="permit cleanup despite owner PID mismatch")
    args = parser.parse_args()
    ownership_path = Path(args.ownership)
    owner = json.loads(ownership_path.read_text())
    if owner.get("owner_uid") != os.getuid() and not args.emergency:
        raise SystemExit("ownership file belongs to another UID; use --emergency only after manual verification")
    results = {}
    for name in ("tui_pgid", "daemon_pgid"):
        pgid = owner.get(name)
        if pgid:
            results[name] = terminate_process_group(int(pgid), args.grace)
    for raw in owner.get("owned_files", []):
        path = Path(raw)
        if owned_path(path, owner) and path.exists():
            path.unlink()
            results[str(path)] = "removed"
    ownership_path.unlink(missing_ok=True)
    print(json.dumps(results, indent=2, sort_keys=True))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
