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
import threading
import time

ROOT = Path(__file__).resolve().parents[1]

VALIDATION_PROFILES = ("developer", "pre-merge", "release")
VALIDATION_ENV = {
    "CARGO_INCREMENTAL": "0",
    "CARGO_PROFILE_DEV_DEBUG": "0",
    "CARGO_PROFILE_TEST_DEBUG": "0",
}

GOVERNED_TARGET_DIR = ROOT / "target"

FULL_TEST_COVERED_TARGETS = [
    "runtime_performance_governance_tests",
    "performance_benchmark_governance_tests",
    "daemon_tui_boundary_governance_tests",
    "architecture_dependency_governance_tests",
    "architecture_refactoring_governance_tests",
    "architecture_modernization_roadmap_tests",
    "relative_strength_benchmark_modularization_tests",
    "ipc_handlers_modularization_tests",
    "release_validation_pipeline_optimization_tests",
    "developer_validation_workflow_tests",
    "release_pipeline_parallelization_tests",
    "release_critical_path_optimization_tests",
    "release_build_dependency_optimization_tests",
    "agent_workspace_policy_governance_tests",
    "release_cache_artifact_reuse_tests",
    "release_dependency_compilation_deep_dive_tests",
    "market_breadth_color_scaling_tests",
    "security_governance_tests",
    "release_engineering_governance_tests",
    "release_check_performance_optimization_tests",
    "operational_readiness_governance_tests",
]


def git_path(argument: str) -> Path:
    value = subprocess.check_output(
        ["git", "rev-parse", argument], cwd=ROOT, text=True
    ).strip()
    path = Path(value)
    return (ROOT / path).resolve() if not path.is_absolute() else path.resolve()


def workspace_policy_evidence(args: argparse.Namespace, target: str) -> dict:
    execution_path = ROOT.resolve()
    git_root = Path(
        subprocess.check_output(
            ["git", "rev-parse", "--show-toplevel"], cwd=ROOT, text=True
        ).strip()
    ).resolve()
    git_dir = git_path("--git-dir")
    common_dir = git_path("--git-common-dir")
    if git_root != execution_path:
        raise RuntimeError(
            f"agent workspace policy requires repository root {execution_path}, got {git_root}"
        )
    if git_dir != common_dir:
        raise RuntimeError(
            "agent workspace policy forbids linked git worktrees; use the main repository checkout"
        )
    if "CARGO_TARGET_DIR" in os.environ:
        raise RuntimeError(
            "agent workspace policy forbids CARGO_TARGET_DIR; preserve the repository target directory"
        )
    metadata = json.loads(
        subprocess.check_output(
            ["cargo", "metadata", "--no-deps", "--locked", "--format-version", "1"],
            cwd=ROOT,
            text=True,
            env={**os.environ, **VALIDATION_ENV, "CARGO_TERM_COLOR": "never"},
        )
    )
    workspace_root = Path(metadata["workspace_root"]).resolve()
    target_directory = Path(metadata["target_directory"]).resolve()
    if workspace_root != execution_path:
        raise RuntimeError(
            f"Cargo workspace root must be {execution_path}, got {workspace_root}"
        )
    if target_directory != GOVERNED_TARGET_DIR.resolve():
        raise RuntimeError(
            f"Cargo target directory must be {GOVERNED_TARGET_DIR.resolve()}, got {target_directory}"
        )
    toolchain = subprocess.check_output(["rustc", "--version"], cwd=ROOT, text=True).strip()
    return {
        "execution_path": str(execution_path),
        "workspace_type": "main_checkout",
        "worktree_used": False,
        "temporary_or_copied_repository_used": False,
        "git_directory": str(git_dir),
        "git_common_directory": str(common_dir),
        "cargo_target_directory": str(target_directory),
        "cargo_target_reuse_allowed": True,
        "fingerprint_authority": "Cargo",
        "command_results_cached_as_pass": False,
        "toolchain": toolchain,
        "target": target,
        "features": "all",
        "targets": "all",
        "lockfile": str(ROOT / "Cargo.lock"),
        "validation_profile": args.validation_profile,
        "incremental": False,
        "compilation_environment": VALIDATION_ENV,
    }


def run(
    argv: list[str],
    report: dict,
    *,
    stage: str,
    capture: bool = False,
    coverage: list[str] | None = None,
    depends_on: list[str] | None = None,
    cargo_cache_evidence: bool = False,
) -> str:
    started = time.monotonic()
    capture_process = capture or cargo_cache_evidence
    completed = subprocess.run(
        argv,
        cwd=ROOT,
        text=True,
        capture_output=capture_process,
        env={**os.environ, **VALIDATION_ENV, "CARGO_TERM_COLOR": "never"},
    )
    if cargo_cache_evidence:
        if completed.stdout:
            print(completed.stdout, end="", file=sys.stdout)
        if completed.stderr:
            print(completed.stderr, end="", file=sys.stderr)
    duration = round(time.monotonic() - started, 3)
    result = {
        "stage": stage,
        "argv": argv,
        "exit_code": completed.returncode,
        "duration_seconds": duration,
    }
    if coverage:
        result["covers"] = coverage
    if depends_on:
        result["depends_on"] = depends_on
    if cargo_cache_evidence:
        cargo_lines = [line.strip() for line in completed.stderr.splitlines()]
        fresh_units = sum(line.startswith("Fresh ") for line in cargo_lines)
        compiling_units = sum(line.startswith("Compiling ") for line in cargo_lines)
        dirty_units = sum(line.startswith("Dirty ") for line in cargo_lines)
        result["cargo_cache_evidence"] = {
            "source": "cargo verbose unit status",
            "fresh_units": fresh_units,
            "compiling_units": compiling_units,
            "dirty_units": dirty_units,
            "classification": "warm_unchanged" if compiling_units == 0 else "rebuilt_units",
            "command_result_cached_as_pass": False,
        }
    if capture:
        result["stdout"] = completed.stdout.strip()
        result["stderr"] = completed.stderr.strip()
    with report["report_lock"]:
        report["commands"].append(result)
        report["timeline"][stage] = round(report["timeline"].get(stage, 0.0) + duration, 3)
    if completed.returncode != 0:
        next_actions = {
            "developer": "fix the first failing stage and rerun the developer tier",
            "pre-merge": "fix the first failing stage and rerun the pre-merge tier; developer success is insufficient",
            "release": "fix the first failing release stage and rerun the complete release tier from a clean worktree",
        }
        profile = report["validation_profile"]
        raise RuntimeError(
            f"validation stage {stage!r} failed for profile {profile!r}: {' '.join(argv)}; "
            f"next action: {next_actions[profile]}"
        )
    return completed.stdout.strip() if capture else ""


def run_parallel(
    tasks: list[dict],
    report: dict,
    *,
    group: str,
) -> dict[str, str]:
    started = time.monotonic()
    results: dict[str, str] = {}
    errors: dict[str, str] = {}
    lock = threading.Lock()

    def execute(task: dict) -> None:
        try:
            output = run(report=report, **task)
            with lock:
                results[task["stage"]] = output
        except RuntimeError as error:
            with lock:
                errors[task["stage"]] = str(error)

    threads = [threading.Thread(target=execute, args=(task,), name=task["stage"]) for task in tasks]
    for thread in threads:
        thread.start()
    for thread in threads:
        thread.join()
    with report["report_lock"]:
        report["parallel_groups"].append(
            {
                "name": group,
                "stages": [task["stage"] for task in tasks],
                "duration_seconds": round(time.monotonic() - started, 3),
                "failures": errors,
            }
        )
    if errors:
        details = "; ".join(f"{stage}: {message}" for stage, message in sorted(errors.items()))
        raise RuntimeError(f"parallel group {group!r} failed: {details}")
    return results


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
        ROOT / "docs/developer_validation_workflow.md": package / "docs/developer_validation_workflow.md",
        ROOT / "docs/validation_tier_registry.toml": package / "docs/validation_tier_registry.toml",
        ROOT / "docs/release_pipeline_registry.toml": package / "docs/release_pipeline_registry.toml",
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
    parser.add_argument(
        "--validation-profile",
        choices=VALIDATION_PROFILES,
        default="release",
        help="developer: compile/lint; pre-merge: add full tests; release: add artifacts, benchmark, audit, identity, and package",
    )
    args = parser.parse_args()

    started = time.monotonic()
    report: dict = {
        "passed": False,
        "commands": [],
        "timeline": {},
        "parallel_groups": [],
        "report_lock": threading.Lock(),
        "audit": "not-run",
        "validation_profile": args.validation_profile,
        "purpose": {
            "developer": "fast local coding feedback",
            "pre-merge": "integration confidence with the complete regression and governance suite",
            "release": "production artifact assurance",
        }[args.validation_profile],
        "release_eligible": args.validation_profile == "release",
        "compilation_policy": {
            "environment": VALIDATION_ENV,
            "reason": "validation artifacts omit unused debuginfo and incremental state; release artifacts remain release-profile builds",
        },
        "cargo_invocation_graph": [
            {"stage": "format", "depends_on": []},
            {"stage": "check", "depends_on": ["format"]},
            {"stage": "clippy", "depends_on": ["check"]},
            {"stage": "tests", "depends_on": ["clippy"], "parallel_group": "release_core", "profiles": ["pre-merge", "release"]},
            {"stage": "release_build", "depends_on": ["clippy"], "parallel_group": "release_core", "profiles": ["release"]},
            {"stage": "security_audit", "depends_on": ["clippy"], "parallel_group": "release_core", "profiles": ["release"]},
            {"stage": "performance", "depends_on": ["release_build"], "profiles": ["release"]},
            {"stage": "binary_identity", "depends_on": ["release_build"], "parallel_group": "identity_checks", "profiles": ["release"]},
            {"stage": "package", "depends_on": ["tests", "release_build", "security_audit", "performance", "binary_identity"], "profiles": ["release"]},
            {"stage": "checksum", "depends_on": ["package"], "profiles": ["release"]},
        ],
        "optimized_coverage": {
            "full_test_command_covers": FULL_TEST_COVERED_TARGETS,
            "standalone_duplicate_test_commands": 0,
        },
    }
    try:
        if args.package_dir and args.validation_profile != "release":
            raise RuntimeError("package assembly requires --validation-profile release")
        if not args.allow_dirty:
            status = subprocess.check_output(["git", "status", "--porcelain"], cwd=ROOT, text=True)
            if status.strip():
                raise RuntimeError("validation requires a clean Git worktree")
        version = package_version()
        commit = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()
        target = target_triple()
        report.update({"version": version, "commit": commit, "target": target, "host": platform.platform()})
        report["workspace_policy"] = workspace_policy_evidence(args, target)

        run(["cargo", "fmt", "--check"], report, stage="format")
        run(
            ["cargo", "check", "--all-targets", "--all-features", "--locked"],
            report,
            stage="check",
            depends_on=["format"],
        )
        run(
            ["cargo", "clippy", "--all-targets", "--all-features", "--locked", "--", "-D", "warnings"],
            report,
            stage="clippy",
            depends_on=["check"],
        )
        if args.validation_profile == "developer":
            report["command_count"] = len(report["commands"])
            report["total_duration_seconds"] = round(time.monotonic() - started, 3)
            report["passed"] = True
            return 0
        if args.validation_profile == "pre-merge":
            run(
                ["cargo", "test", "--all-targets", "--all-features", "--locked"],
                report,
                stage="tests",
                coverage=FULL_TEST_COVERED_TARGETS,
                depends_on=["clippy"],
            )
            report["command_count"] = len(report["commands"])
            report["total_duration_seconds"] = round(time.monotonic() - started, 3)
            report["passed"] = True
            return 0

        release_tasks = [
            {
                "argv": ["cargo", "test", "--all-targets", "--all-features", "--locked"],
                "stage": "tests",
                "coverage": FULL_TEST_COVERED_TARGETS,
                "depends_on": ["clippy"],
            },
            {
                "argv": ["cargo", "build", "--release", "--workspace", "--bins", "--example", "performance_baseline", "--locked", "-v"],
                "stage": "release_build",
                "depends_on": ["clippy"],
                "cargo_cache_evidence": True,
            },
        ]
        if shutil.which("cargo-audit"):
            release_tasks.append(
                {
                    "argv": ["cargo", "audit", "--no-fetch"],
                    "stage": "security_audit",
                    "depends_on": ["clippy"],
                }
            )
        run_parallel(release_tasks, report, group="release_core")
        release_build_command = next(
            command for command in report["commands"] if command["stage"] == "release_build"
        )
        report["release_cache_evidence"] = release_build_command["cargo_cache_evidence"]
        report["audit"] = "completed" if len(release_tasks) == 3 else "unavailable"

        run(
            ["scripts/performance-benchmark.sh", "check", "--runs", "5", "--skip-build"],
            report,
            stage="performance",
            depends_on=["release_build"],
        )

        identity_outputs = run_parallel(
            [
                {
                    "argv": [str(ROOT / "target/release/moo-daemon"), "--version"],
                    "stage": "moo_daemon_identity",
                    "capture": True,
                    "depends_on": ["release_build"],
                },
                {
                    "argv": [str(ROOT / "target/release/moo-tui"), "--version"],
                    "stage": "moo_tui_identity",
                    "capture": True,
                    "depends_on": ["release_build"],
                },
            ],
            report,
            group="identity_checks",
        )
        lines = {
            "moo-daemon": identity_outputs["moo_daemon_identity"],
            "moo-tui": identity_outputs["moo_tui_identity"],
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
        report.pop("report_lock", None)
        report.setdefault("command_count", len(report["commands"]))
        report.setdefault("total_duration_seconds", round(time.monotonic() - started, 3))
        if args.json_report:
            args.json_report.parent.mkdir(parents=True, exist_ok=True)
            args.json_report.write_text(json.dumps(report, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    return 0 if report["passed"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
