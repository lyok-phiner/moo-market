#!/usr/bin/env python3
"""Run the governed Moo pre-release gate and optionally assemble a package."""
from __future__ import annotations

import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import shutil
import subprocess
import sys
import time

ROOT = Path(__file__).resolve().parents[1]

FULL_TEST_COVERED_TARGETS = [
    "runtime_performance_governance_tests",
    "performance_benchmark_governance_tests",
    "daemon_tui_boundary_governance_tests",
    "architecture_dependency_governance_tests",
    "architecture_refactoring_governance_tests",
    "architecture_modernization_roadmap_tests",
    "relative_strength_benchmark_modularization_tests",
    "ipc_handlers_modularization_tests",
    "security_governance_tests",
    "release_engineering_governance_tests",
    "release_check_performance_optimization_tests",
    "operational_readiness_governance_tests",
]


def run(
    argv: list[str],
    report: dict,
    *,
    stage: str,
    capture: bool = False,
    coverage: list[str] | None = None,
) -> str:
    started = time.monotonic()
    completed = subprocess.run(
        argv,
        cwd=ROOT,
        text=True,
        capture_output=capture,
        env={**os.environ, "CARGO_TERM_COLOR": "never"},
    )
    duration = round(time.monotonic() - started, 3)
    result = {
        "stage": stage,
        "argv": argv,
        "exit_code": completed.returncode,
        "duration_seconds": duration,
    }
    if coverage:
        result["covers"] = coverage
    if capture:
        result["stdout"] = completed.stdout.strip()
        result["stderr"] = completed.stderr.strip()
    report["commands"].append(result)
    report["timeline"][stage] = round(report["timeline"].get(stage, 0.0) + duration, 3)
    if completed.returncode != 0:
        raise RuntimeError(f"release gate failed: {' '.join(argv)}")
    return completed.stdout.strip() if capture else ""


def package_version() -> str:
    import tomllib

    with (ROOT / "Cargo.toml").open("rb") as stream:
        return tomllib.load(stream)["package"]["version"]


def target_triple() -> str:
    output = subprocess.check_output(["rustc", "-vV"], cwd=ROOT, text=True)
    for line in output.splitlines():
        if line.startswith("host: "):
            return line.removeprefix("host: ")
    raise RuntimeError("rustc host target unavailable")


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def validate_version_lines(lines: dict[str, str], version: str, commit: str, target: str) -> None:
    for binary, line in lines.items():
        required = [binary, version, f"commit={commit}", "timestamp=", "rustc=", f"target={target}"]
        for marker in required:
            if marker not in line:
                raise RuntimeError(f"{binary} version output missing {marker!r}: {line}")


def package_copy_map(package: Path) -> dict[Path, Path]:
    return {
        ROOT / "target/release/moo-daemon": package / "bin/moo-daemon",
        ROOT / "target/release/moo-tui": package / "bin/moo-tui",
        ROOT / "config/moo.example.toml": package / "config/moo.example.toml",
        ROOT / "docs/release_governance.md": package / "docs/release_governance.md",
        ROOT / "docs/release_manifest.toml": package / "docs/release_manifest.toml",
        ROOT / "docs/operational_readiness_governance.md": package / "docs/operational_readiness_governance.md",
        ROOT / "docs/operational_readiness_registry.toml": package / "docs/operational_readiness_registry.toml",
        ROOT / "docs/operational-runbook.md": package / "docs/operational-runbook.md",
        ROOT / "scripts/operational-readiness.py": package / "scripts/operational-readiness.py",
        ROOT / "scripts/operational-readiness.sh": package / "scripts/operational-readiness.sh",
        ROOT / "scripts/diagnose-runtime.sh": package / "scripts/diagnose-runtime.sh",
        ROOT / "docs/performance_governance.md": package / "docs/performance_governance.md",
        ROOT / "docs/performance_benchmark_registry.toml": package / "docs/performance_benchmark_registry.toml",
        ROOT / "docs/performance_baseline.json": package / "docs/performance_baseline.json",
        ROOT / "docs/architecture_dependency_governance.md": package / "docs/architecture_dependency_governance.md",
        ROOT / "docs/architecture_dependency_registry.toml": package / "docs/architecture_dependency_registry.toml",
        ROOT / "docs/architecture_refactoring_governance.md": package / "docs/architecture_refactoring_governance.md",
        ROOT / "docs/architecture_modularity_registry.toml": package / "docs/architecture_modularity_registry.toml",
        ROOT / "docs/architecture_modernization_roadmap.md": package / "docs/architecture_modernization_roadmap.md",
        ROOT / "docs/architecture_modernization_registry.toml": package / "docs/architecture_modernization_registry.toml",
        ROOT / "scripts/performance-benchmark.py": package / "scripts/performance-benchmark.py",
        ROOT / "scripts/performance-benchmark.sh": package / "scripts/performance-benchmark.sh",
        ROOT / "docs/ipc_contract_registry.toml": package / "docs/ipc_contract_registry.toml",
        ROOT / "docs/security_data_registry.toml": package / "docs/security_data_registry.toml",
        ROOT / "Cargo.lock": package / "Cargo.lock",
    }


def assemble_package(destination: Path, version: str, target: str, metadata: dict) -> Path:
    package = destination / f"moo-{version}-{target}"
    if package.exists():
        shutil.rmtree(package)
    (package / "bin").mkdir(parents=True)
    (package / "config").mkdir()
    (package / "docs").mkdir()
    (package / "scripts").mkdir()
    for source, target_path in package_copy_map(package).items():
        if not source.is_file():
            raise RuntimeError(f"required release artifact missing: {source.relative_to(ROOT)}")
        shutil.copy2(source, target_path)
    (package / "release-metadata.json").write_text(
        json.dumps(metadata, indent=2, sort_keys=True) + "\n", encoding="utf-8"
    )
    entries = []
    for path in sorted(package.rglob("*")):
        if path.is_file() and path.name != "SHA256SUMS":
            entries.append(f"{sha256(path)}  {path.relative_to(package)}")
    (package / "SHA256SUMS").write_text("\n".join(entries) + "\n", encoding="utf-8")
    return package


def verify_package(package: Path) -> None:
    checksum_file = package / "SHA256SUMS"
    if not checksum_file.is_file():
        raise RuntimeError("package checksum file missing")
    expected_paths = {
        target.relative_to(package).as_posix() for target in package_copy_map(package).values()
    }
    expected_paths.add("release-metadata.json")
    lines = [line for line in checksum_file.read_text(encoding="utf-8").splitlines() if line]
    actual_paths = set()
    for line in lines:
        digest, relative = line.split("  ", 1)
        path = package / relative
        if not path.is_file():
            raise RuntimeError(f"checksummed package artifact missing: {relative}")
        if sha256(path) != digest:
            raise RuntimeError(f"package checksum mismatch: {relative}")
        actual_paths.add(relative)
    if actual_paths != expected_paths:
        missing = sorted(expected_paths - actual_paths)
        extra = sorted(actual_paths - expected_paths)
        raise RuntimeError(f"package inventory mismatch: missing={missing}, extra={extra}")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--json-report", type=Path)
    parser.add_argument("--package-dir", type=Path)
    parser.add_argument("--allow-dirty", action="store_true", help="development verification only")
    args = parser.parse_args()

    started = time.monotonic()
    report: dict = {
        "passed": False,
        "commands": [],
        "timeline": {},
        "audit": "not-run",
        "optimized_coverage": {
            "full_test_command_covers": FULL_TEST_COVERED_TARGETS,
            "standalone_duplicate_test_commands": 0,
        },
    }
    try:
        if not args.allow_dirty:
            status = subprocess.check_output(["git", "status", "--porcelain"], cwd=ROOT, text=True)
            if status.strip():
                raise RuntimeError("release requires a clean Git worktree")
        version = package_version()
        commit = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()
        target = target_triple()
        report.update({"version": version, "commit": commit, "target": target, "host": platform.platform()})

        run(["cargo", "fmt", "--check"], report, stage="format")
        run(
            ["cargo", "check", "--all-targets", "--all-features", "--locked"],
            report,
            stage="check",
        )
        run(
            ["cargo", "clippy", "--all-targets", "--all-features", "--locked", "--", "-D", "warnings"],
            report,
            stage="clippy",
        )
        run(
            ["cargo", "test", "--all-targets", "--all-features", "--locked"],
            report,
            stage="tests",
            coverage=FULL_TEST_COVERED_TARGETS,
        )
        run(
            ["cargo", "build", "--release", "--bins", "--example", "performance_baseline", "--locked"],
            report,
            stage="release_build",
        )
        run(
            ["scripts/performance-benchmark.sh", "check", "--runs", "5", "--skip-build"],
            report,
            stage="performance",
        )

        if shutil.which("cargo-audit"):
            run(["cargo", "audit", "--no-fetch"], report, stage="security_audit")
            report["audit"] = "completed"
        else:
            report["audit"] = "unavailable"

        lines = {
            "moo-daemon": run(
                [str(ROOT / "target/release/moo-daemon"), "--version"],
                report,
                stage="binary_identity",
                capture=True,
            ),
            "moo-tui": run(
                [str(ROOT / "target/release/moo-tui"), "--version"],
                report,
                stage="binary_identity",
                capture=True,
            ),
        }
        validate_version_lines(lines, version, commit, target)
        report["version_lines"] = lines
        metadata = {**{key: report[key] for key in ["version", "commit", "target"]}, "binaries": lines}
        if args.package_dir:
            package_started = time.monotonic()
            package = assemble_package(args.package_dir.resolve(), version, target, metadata)
            report["timeline"]["package"] = round(time.monotonic() - package_started, 3)
            checksum_started = time.monotonic()
            verify_package(package)
            report["timeline"]["checksum"] = round(time.monotonic() - checksum_started, 3)
            report["package"] = str(package)
            report["package_checksum_file"] = str(package / "SHA256SUMS")
            report["package_verified"] = True
        report["command_count"] = len(report["commands"])
        report["total_duration_seconds"] = round(time.monotonic() - started, 3)
        report["passed"] = True
    except (OSError, RuntimeError, subprocess.CalledProcessError, ValueError) as error:
        report["error"] = str(error)
        print(f"release-check: {error}", file=sys.stderr)
    finally:
        report.setdefault("command_count", len(report["commands"]))
        report.setdefault("total_duration_seconds", round(time.monotonic() - started, 3))
        if args.json_report:
            args.json_report.parent.mkdir(parents=True, exist_ok=True)
            args.json_report.write_text(json.dumps(report, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    return 0 if report["passed"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
