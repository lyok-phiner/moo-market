# Testing Strategy

## Purpose

Use the smallest auditable test tier that proves the change, while retaining explicit full-regression triggers. Selection is data-driven by `test-manifests/change-test-map.toml` and optional phase manifests in `test-manifests/phases/`.

Fixture layout, `FixtureLoader`, test isolation, and the mandatory Unit / Integration / Governance / Architecture / Performance / Boundary / Fixture / Smoke categories are governed by `docs/test_infrastructure_governance.md`, `tests/fixture_registry.toml`, and `tests/test_category_registry.toml`. IPC compatibility fixtures and contract changes additionally follow `docs/ipc_contract_governance.md` and `docs/ipc_contract_registry.toml`. Domain model and shared-calculation changes follow `docs/domain_model_governance.md` and `docs/domain_model_registry.toml`. Metrics, logs, error classes, diagnostic context, and lifecycle observability follow `docs/observability_governance.md` and `docs/observability_registry.toml`. Sensitive data, credentials, configuration, IPC validation, local files, diagnostics, and dependency risk follow `docs/security_governance.md` and `docs/security_data_registry.toml`. Versioning, pinned toolchains, locked builds, release validation, package inventory, migration, and rollback follow `docs/release_governance.md` and `docs/release_manifest.toml`. Runtime health, recovery, lifecycle cleanup, safe support evidence, backup/restore verification, maintenance, and incident response follow `docs/operational_readiness_governance.md` and `docs/operational_readiness_registry.toml`. Runtime performance baselines, benchmark ownership, hot paths, sample policy, and absolute/relative regression thresholds follow `docs/performance_governance.md`, `docs/performance_benchmark_registry.toml`, and `docs/performance_baseline.json`. Module layers, owners, dependency direction, cycle containment, coupling, and external crate placement follow `docs/architecture_dependency_governance.md` and `docs/architecture_dependency_registry.toml`. Behavior-preserving refactoring, module cohesion, oversized-module caps, before/after graph evidence, and SCC migration planning follow `docs/architecture_refactoring_governance.md` and `docs/architecture_modularity_registry.toml`. Modernization order, candidate completeness, prerequisites, target architecture, and safety gates follow `docs/architecture_modernization_roadmap.md` and `docs/architecture_modernization_registry.toml`.

## Tiers

| Tier | Name | Commands / intent |
|---|---|---|
| 0 | smoke | `cargo fmt --check`, `cargo check --lib --bins`, `git diff --check` |
| 1 | focused | Named integration targets directly mapped to changed paths |
| 2 | component | Affected subsystem regression targets |
| 3 | integration | Cross-boundary targets, e.g. TUI ↔ IPC ↔ daemon |
| 4 | live | `scripts/run-live-acceptance.py` with a data profile |
| 5 | full | `cargo test --all-targets --all-features -- --test-threads=1` and full clippy |

Cargo does not compile individual touched files. `cargo check --lib --bins` narrows targets but still follows Cargo's dependency graph and incremental cache.

## Runner

```bash
scripts/test-phase.sh --changed src/tui/benchmark_diagnostics.rs --tier focused
scripts/test-phase.sh --manifest phase-462a4 --dry-run
scripts/test-phase.sh --list
scripts/test-phase.sh --manifest diagnostic-only --json-report /tmp/report.json
```

The runner prints exact commands, selected targets, skipped tiers, durations, and exit codes. An auditable mapping is required; the runtime does not guess from filenames alone.

## Full regression triggers

Tier 5 is mandatory for:

- protocol or serialized IPC schema changes;
- shared public `Security`/API type changes;
- `build.rs`, proto, Cargo feature, or dependency changes;
- daemon lifecycle or broad cross-cutting refactors;
- release/milestone closure or pre-merge broad feature validation.

Tier 5 is not automatically required for:

- acceptance-only artifact capture;
- script/profile/documentation-only changes;
- localized diagnostic output changes with focused serialization/lifecycle tests;
- localized deterministic test fixes.

Run Tier 5 periodically before major milestones, after a configured sequence of focused phases, and before merging broad feature branches.

## Adding mappings and manifests

Add a `[[rules]]` entry with path patterns, focused/component/integration targets, live and full-regression flags, and a reason. A phase manifest may add explicit tests and a live profile without creating a phase-specific shell script.

New integration targets must also be added exactly once to `tests/test_category_registry.toml`. New committed fixture files must be domain-named under `tests/fixtures/`, registered in `tests/fixture_registry.toml`, and loaded through `tests/support::FixtureLoader`.

## Cargo organization guidance

The repository has named integration targets, so commands such as `cargo test --test tui_live_lifecycle_tests` already avoid unrelated targets. Split targets only when a large target forces unrelated domains to run; do not split for appearance. New tests should use stable domain-prefixed names when module filtering is useful.

## Short Phase template

```text
Goal
Baseline
Allowed scope
Forbidden scope
Hard gates
Execution profile/test manifest
Failure rule
Artifacts
Report
```

If a mandatory observed-directly gate fails: mark BLOCKED, stop, and do not claim completion.
