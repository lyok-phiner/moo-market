#!/usr/bin/env python3
"""Shared helpers for tiered tests and live acceptance tooling."""
from __future__ import annotations

import fnmatch
import hashlib
import json
import os
from pathlib import Path
import time
import tomllib
from typing import Any

ROOT = Path(__file__).resolve().parents[2]
PROFILE_DIR = ROOT / "test-manifests" / "live-profiles"
MANIFEST_DIR = ROOT / "test-manifests" / "phases"
MAPPING_PATH = ROOT / "test-manifests" / "change-test-map.toml"

RECOGNIZED_EVENTS = {
    "RequestPlanned", "RequestIssued", "DaemonRequestReceived",
    "ResponseReceived", "ResponseAccepted", "ResponseRejected",
    "CacheTransition", "RetryScheduled", "RetryIssued",
}


def load_json(path: Path) -> dict[str, Any]:
    return json.loads(path.read_text())


def load_profile(name_or_path: str) -> dict[str, Any]:
    path = Path(name_or_path)
    if not path.exists():
        path = PROFILE_DIR / f"{name_or_path}.json"
    if not path.exists():
        raise FileNotFoundError(f"live profile not found: {name_or_path}")
    profile = load_json(path)
    profile["_path"] = str(path)
    return profile


def load_manifest(name_or_path: str) -> dict[str, Any]:
    path = Path(name_or_path)
    if not path.exists():
        path = MANIFEST_DIR / f"{name_or_path}.toml"
    if not path.exists():
        raise FileNotFoundError(f"phase manifest not found: {name_or_path}")
    with path.open("rb") as handle:
        manifest = tomllib.load(handle)
    manifest["_path"] = str(path)
    return manifest


def load_mapping() -> dict[str, Any]:
    with MAPPING_PATH.open("rb") as handle:
        return tomllib.load(handle)


def matching_rules(paths: list[str]) -> list[dict[str, Any]]:
    rules = load_mapping().get("rules", [])
    matched: list[dict[str, Any]] = []
    for rule in rules:
        if any(fnmatch.fnmatch(path, pattern) for path in paths for pattern in rule["paths"]):
            matched.append(rule)
    return matched


def read_jsonl(path: Path) -> tuple[list[dict[str, Any]], list[str]]:
    events: list[dict[str, Any]] = []
    errors: list[str] = []
    if not path.exists():
        return events, [f"missing JSONL file: {path}"]
    for line_no, raw in enumerate(path.read_text().splitlines(), 1):
        if not raw.strip():
            continue
        try:
            value = json.loads(raw)
        except json.JSONDecodeError as exc:
            errors.append(f"{path}:{line_no}: invalid JSON: {exc}")
            continue
        if not isinstance(value, dict):
            errors.append(f"{path}:{line_no}: event is not an object")
            continue
        event = value.get("event")
        if event not in RECOGNIZED_EVENTS:
            errors.append(f"{path}:{line_no}: unrecognized event: {event!r}")
        events.append(value)
    return events, errors


def select(events: list[dict[str, Any]], spec: dict[str, Any]) -> list[dict[str, Any]]:
    source = spec.get("source")
    return [event for event in events if all(event.get(k) == v for k, v in spec.items() if k not in {"source", "count"})]


def validate_diagnostics(tui_path: Path, daemon_path: Path, profile: dict[str, Any]) -> dict[str, Any]:
    tui, errors = read_jsonl(tui_path)
    daemon, daemon_errors = read_jsonl(daemon_path)
    errors.extend(daemon_errors)
    streams = {"tui": tui, "daemon": daemon}
    counts: list[dict[str, Any]] = []

    for assertion in profile.get("counts", []):
        source = assertion["source"]
        matches = select(streams[source], assertion)
        expected = assertion["count"]
        counts.append({"assertion": assertion, "actual": len(matches)})
        if len(matches) != expected:
            errors.append(f"count mismatch {assertion}: expected {expected}, got {len(matches)}")

    resolved: dict[str, dict[str, Any]] = {}
    for name, selector in profile.get("selectors", {}).items():
        matches = select(streams[selector["source"]], selector)
        if len(matches) != 1:
            errors.append(f"selector {name!r} expected one event, got {len(matches)}")
        elif matches:
            resolved[name] = matches[0]

    equalities: list[dict[str, Any]] = []
    for equality in profile.get("equalities", []):
        left_name, left_field = equality["left"].split(".", 1)
        right_name, right_field = equality["right"].split(".", 1)
        if left_name not in resolved or right_name not in resolved:
            continue
        left = resolved[left_name].get(left_field)
        right = resolved[right_name].get(right_field)
        equalities.append({"left": equality["left"], "right": equality["right"], "left_value": left, "right_value": right})
        if left != right:
            errors.append(f"correlation mismatch {equality['left']}={left!r} != {equality['right']}={right!r}")

    for duplicate in profile.get("no_duplicates", []):
        matches = select(streams[duplicate["source"]], duplicate)
        if len(matches) > 1:
            errors.append(f"duplicate events for {duplicate}: {len(matches)}")

    for ordered in profile.get("ordered", []):
        stream = streams[ordered["source"]]
        cursor = -1
        observed: list[int] = []
        for expected in ordered["events"]:
            next_index = next(
                (index for index in range(cursor + 1, len(stream)) if select([stream[index]], expected)),
                None,
            )
            if next_index is None:
                errors.append(f"ordered lifecycle missing after index {cursor}: {expected}")
                break
            cursor = next_index
            observed.append(next_index)
        if len(observed) == len(ordered["events"]):
            counts.append({"ordered": ordered, "indices": observed})

    transitions = profile.get("legal_cache_transitions", [])
    if transitions:
        legal = {tuple(item) for item in transitions}
        for event in tui:
            if event.get("event") == "CacheTransition" and (event.get("from"), event.get("to")) not in legal:
                errors.append(f"illegal cache transition: {event.get('from')} -> {event.get('to')}")

    retry_sequence = profile.get("retry_sequence", [])
    if retry_sequence:
        actual = [event.get("event") for event in tui if event.get("event") in retry_sequence]
        cursor = 0
        for event_name in actual:
            if cursor < len(retry_sequence) and event_name == retry_sequence[cursor]:
                cursor += 1
        if cursor != len(retry_sequence):
            errors.append(f"retry sequence missing: expected {retry_sequence}, observed {actual}")

    return {
        "profile": profile.get("name"),
        "passed": not errors,
        "errors": errors,
        "counts": counts,
        "equalities": equalities,
        "tui_event_count": len(tui),
        "daemon_event_count": len(daemon),
        "validated_at_epoch_ms": int(time.time() * 1000),
    }


def file_metadata(path: Path) -> dict[str, Any]:
    if not path.exists():
        return {"path": str(path), "exists": False}
    data = path.read_bytes()
    stat = path.stat()
    return {
        "path": str(path), "exists": True, "bytes": len(data),
        "lines": len(data.splitlines()), "sha256": hashlib.sha256(data).hexdigest(),
        "modified_epoch": stat.st_mtime,
    }


def write_json(path: Path, value: Any) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(value, indent=2, sort_keys=True) + "\n")


def generate_config(profile: dict, artifacts_dir: Path) -> Path | None:
    """If the profile contains a 'config_overrides' key, generate a temporary
    TOML config at artifacts_dir/config.toml and return its path."""
    overrides = profile.get("config_overrides")
    if not overrides:
        return None
    path = artifacts_dir / "config.toml"
    path.parent.mkdir(parents=True, exist_ok=True)
    lines = ["[indicators]", "[indicators.relative_strength]"]
    default_bench = overrides.get("default_benchmark")
    if default_bench:
        lines.append(f'benchmark = "{default_bench}"')
    else:
        lines.append('benchmark = "US.QQQ"')
    bench_overrides = overrides.get("benchmark_overrides", {})
    if bench_overrides:
        lines.append("[indicators.relative_strength.benchmark_overrides]")
        for subject, bench in bench_overrides.items():
            lines.append(f'"{subject}" = "{bench}"')
    path.write_text("\n".join(lines) + "\n")
    return path


def terminate_process_group(pid: int, grace_seconds: float = 5.0) -> str:
    import signal
    try:
        os.killpg(pid, signal.SIGTERM)
    except ProcessLookupError:
        return "already-exited"
    deadline = time.monotonic() + grace_seconds
    while time.monotonic() < deadline:
        try:
            os.killpg(pid, 0)
        except ProcessLookupError:
            return "sigterm"
        time.sleep(0.1)
    try:
        os.killpg(pid, signal.SIGKILL)
    except ProcessLookupError:
        return "sigterm"
    return "sigkill"
