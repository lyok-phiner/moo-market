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


def run(argv: list[str], report: dict, *, capture: bool = False) -> str:
    started = time.monotonic()
    completed = subprocess.run(
        argv,
        cwd=ROOT,
        text=True,
        capture_output=capture,
        env={**os.environ, "CARGO_TERM_COLOR": "never"},
    )
    result = {
        "argv": argv,
        "exit_code": completed.returncode,
        "duration_seconds": round(time.monotonic() - started, 3),
    }
    if capture:
        result["stdout"] = completed.stdout.strip()
        result["stderr"] = completed.stderr.strip()
    report["commands"].append(result)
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


def assemble_package(destination: Path, version: str, target: str, metadata: dict) -> Path:
    package = destination / f"moo-{version}-{target}"
    if package.exists():
        shutil.rmtree(package)
    (package / "bin").mkdir(parents=True)
    (package / "config").mkdir()
    (package / "docs").mkdir()
    (package / "scripts").mkdir()
    copies = {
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
    for source, target_path in copies.items():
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


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--json-report", type=Path)
    parser.add_argument("--package-dir", type=Path)
    parser.add_argument("--allow-dirty", action="store_true", help="development verification only")
    args = parser.parse_args()

    report: dict = {"passed": False, "commands": [], "audit": "not-run"}
    try:
        if not args.allow_dirty:
            status = subprocess.check_output(["git", "status", "--porcelain"], cwd=ROOT, text=True)
            if status.strip():
                raise RuntimeError("release requires a clean Git worktree")
        version = package_version()
        commit = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()
        target = target_triple()
        report.update({"version": version, "commit": commit, "target": target, "host": platform.platform()})

        for argv in [
            ["cargo", "fmt", "--check"],
            ["cargo", "check", "--all-targets", "--all-features", "--locked"],
            ["cargo", "clippy", "--all-targets", "--all-features", "--locked", "--", "-D", "warnings"],
            ["cargo", "test", "--all-targets", "--all-features", "--locked"],
            ["cargo", "test", "--test", "runtime_performance_governance_tests", "--locked"],
            ["cargo", "test", "--test", "performance_benchmark_governance_tests", "--locked"],
            ["scripts/performance-benchmark.sh", "check", "--runs", "5"],
            ["cargo", "test", "--test", "daemon_tui_boundary_governance_tests", "--locked"],
            ["cargo", "test", "--test", "architecture_dependency_governance_tests", "--locked"],
            ["cargo", "test", "--test", "architecture_refactoring_governance_tests", "--locked"],
            ["cargo", "test", "--test", "architecture_modernization_roadmap_tests", "--locked"],
            ["cargo", "test", "--test", "relative_strength_benchmark_modularization_tests", "--locked"],
            ["cargo", "test", "--test", "security_governance_tests", "--locked"],
            ["cargo", "test", "--test", "release_engineering_governance_tests", "--locked"],
            ["cargo", "test", "--test", "operational_readiness_governance_tests", "--locked"],
            ["cargo", "build", "--release", "--bins", "--locked"],
        ]:
            run(argv, report)

        if shutil.which("cargo-audit"):
            run(["cargo", "audit", "--no-fetch"], report)
            report["audit"] = "completed"
        else:
            report["audit"] = "unavailable"

        lines = {
            "moo-daemon": run([str(ROOT / "target/release/moo-daemon"), "--version"], report, capture=True),
            "moo-tui": run([str(ROOT / "target/release/moo-tui"), "--version"], report, capture=True),
        }
        validate_version_lines(lines, version, commit, target)
        report["version_lines"] = lines
        metadata = {**{key: report[key] for key in ["version", "commit", "target"]}, "binaries": lines}
        if args.package_dir:
            package = assemble_package(args.package_dir.resolve(), version, target, metadata)
            report["package"] = str(package)
            report["package_checksum_file"] = str(package / "SHA256SUMS")
        report["passed"] = True
    except (OSError, RuntimeError, subprocess.CalledProcessError) as error:
        report["error"] = str(error)
        print(f"release-check: {error}", file=sys.stderr)
    finally:
        if args.json_report:
            args.json_report.parent.mkdir(parents=True, exist_ok=True)
            args.json_report.write_text(json.dumps(report, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    return 0 if report["passed"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
