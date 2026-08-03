#!/usr/bin/env python3
"""CI-mode fixture integrity check: every committed JSON fixture parses and is
registered in tests/fixture_registry.toml. Read-only, bounded, deterministic."""
import json
import pathlib
import sys

root = pathlib.Path(sys.argv[1]) if len(sys.argv) > 1 else pathlib.Path.cwd()
fixtures_dir = root / "tests" / "fixtures"
registry_path = root / "tests" / "fixture_registry.toml"

failures = 0
for fixture in sorted((fixtures_dir / "ipc").glob("*.json")):
    try:
        json.loads(fixture.read_text())
    except Exception as error:  # noqa: BLE001 - report any parse failure
        print(f"invalid fixture {fixture.relative_to(root)}: {error}")
        failures += 1

if registry_path.exists():
    registered = registry_path.read_text()
    for fixture in sorted((fixtures_dir / "ipc").glob("*.json")):
        if fixture.name not in registered:
            print(f"unregistered fixture {fixture.name} (missing in tests/fixture_registry.toml)")
            failures += 1

if failures:
    print(f"fixture check: {failures} failure(s)")
    sys.exit(1)
print(f"fixture check: {len(list((fixtures_dir / 'ipc').glob('*.json')))} JSON fixtures valid")
