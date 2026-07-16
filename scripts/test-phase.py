#!/usr/bin/env python3
"""Tiered, auditable Phase test runner."""
from __future__ import annotations

import argparse
import json
from pathlib import Path
import shlex
import subprocess
import sys
import time

sys.path.insert(0, str(Path(__file__).resolve().parent / "testing"))
from acceptance_lib import MANIFEST_DIR, PROFILE_DIR, ROOT, load_manifest, matching_rules, write_json

TIER_ORDER = {"smoke": 0, "focused": 1, "component": 2, "integration": 3, "full": 5}


def cargo_test(target: str) -> list[str]:
    return ["cargo", "test", "--test", target, "--", "--test-threads=1"]


def unique(items: list[str]) -> list[str]:
    return list(dict.fromkeys(items))


def select_plan(args: argparse.Namespace) -> dict:
    changed = list(args.changed)
    manifest = None
    requested_tier = args.tier
    explicit_tests: list[str] = []
    live_profile = None
    full_required = False
    reasons: list[str] = []
    if args.manifest:
        manifest = load_manifest(args.manifest)
        changed.extend(manifest.get("changed", []))
        requested_tier = requested_tier or manifest.get("tier")
        explicit_tests.extend(manifest.get("tests", []))
        live_profile = manifest.get("live_profile")
        full_required = bool(manifest.get("full_regression_required", False))
        reasons.append(manifest.get("reason", "manifest selection"))
    tier = requested_tier or "focused"
    rules = matching_rules(unique(changed)) if changed else []
    for rule in rules:
        reasons.append(rule["reason"])
        live_profile = live_profile or rule.get("live_profile")
        full_required = full_required or bool(rule.get("requires_full_regression", False))
    if full_required:
        tier = "full"

    focused = unique(explicit_tests + [t for r in rules for t in r.get("focused_tests", [])])
    component = unique(focused + [t for r in rules for t in r.get("component_tests", [])])
    integration = unique(component + [t for r in rules for t in r.get("integration_tests", [])])

    commands: list[dict] = [
        {"tier": "smoke", "kind": "command", "argv": ["cargo", "fmt", "--check"]},
        {"tier": "smoke", "kind": "command", "argv": ["cargo", "check", "--lib", "--bins"]},
        {"tier": "smoke", "kind": "command", "argv": ["git", "diff", "--check"]},
    ]
    selected_tests: list[str] = []
    if TIER_ORDER[tier] >= 1 and tier != "full":
        selected_tests = focused
    if TIER_ORDER[tier] >= 2 and tier != "full":
        selected_tests = component
    if TIER_ORDER[tier] >= 3 and tier != "full":
        selected_tests = integration
    for target in selected_tests:
        commands.append({"tier": "focused" if target in focused else "component", "kind": "test", "target": target, "argv": cargo_test(target)})
    if tier == "full":
        commands.extend([
            {"tier": "full", "kind": "command", "argv": ["cargo", "test", "--all-targets", "--all-features", "--", "--test-threads=1"]},
            {"tier": "full", "kind": "command", "argv": ["cargo", "clippy", "--all-targets", "--all-features", "--", "-D", "warnings"]},
        ])
    return {
        "tier": tier, "changed": unique(changed), "rules": rules,
        "selected_tests": selected_tests, "commands": commands,
        "live_profile": live_profile, "full_regression_required": full_required,
        "reasons": unique([r for r in reasons if r]),
        "skipped_tiers": [name for name, number in TIER_ORDER.items() if number > TIER_ORDER[tier]],
        "manifest": manifest.get("_path") if manifest else None,
    }


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--tier", choices=TIER_ORDER)
    parser.add_argument("--changed", action="append", default=[])
    parser.add_argument("--manifest")
    parser.add_argument("--list", action="store_true")
    parser.add_argument("--dry-run", action="store_true")
    parser.add_argument("--json-report")
    args = parser.parse_args()

    if args.list:
        print("tiers: " + ", ".join(TIER_ORDER))
        print("phase manifests:")
        for path in sorted(MANIFEST_DIR.glob("*.toml")):
            print(f"  {path.stem}")
        print("live profiles:")
        for path in sorted(PROFILE_DIR.glob("*.json")):
            print(f"  {path.stem}")
        return 0
    if not args.changed and not args.manifest:
        parser.error("provide --changed or --manifest (or use --list)")

    plan = select_plan(args)
    print(f"selected tier: {plan['tier']}")
    print("selected tests: " + (", ".join(plan["selected_tests"]) or "none"))
    print("skipped tiers: " + (", ".join(plan["skipped_tiers"]) or "none"))
    if plan["live_profile"]:
        print(f"live profile: {plan['live_profile']} (run separately with scripts/run-live-acceptance.py)")
    for command in plan["commands"]:
        print("+ " + shlex.join(command["argv"]))

    report = {"plan": plan, "dry_run": args.dry_run, "commands": [], "passed": True}
    if not args.dry_run:
        for command in plan["commands"]:
            started = time.monotonic()
            completed = subprocess.run(command["argv"], cwd=ROOT)
            duration = time.monotonic() - started
            result = {**command, "exit_code": completed.returncode, "duration_seconds": round(duration, 3)}
            report["commands"].append(result)
            print(f"[{completed.returncode}] {duration:.3f}s {shlex.join(command['argv'])}")
            if completed.returncode != 0:
                report["passed"] = False
                break
    if args.json_report:
        write_json(Path(args.json_report), report)
    return 0 if report["passed"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
