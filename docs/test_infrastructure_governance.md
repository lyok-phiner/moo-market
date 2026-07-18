# Test Infrastructure and Fixture Governance

## Purpose

Tests must be deterministic, repository-rooted, isolated from the caller's working directory, and independent of network, OpenD, and undeclared environment state unless they are explicitly run as a separate live acceptance gate.

## Test categories

Every integration test target under `tests/*.rs` is registered exactly once in `tests/test_category_registry.toml`. Inline `#[cfg(test)]` modules under `src/` are Unit tests by convention. A test may exercise several concerns, but its target has one primary category.

| Category | Ownership and purpose | Required isolation |
|---|---|---|
| Unit | Owning source module; pure values, transitions, validation, and local invariants | No external process, network, OpenD, or repository fixture unless the unit is specifically a loader |
| Integration | Cross-module or cross-layer behavior in one test process | Temp resources or registered fixtures; no live external dependency |
| Governance | Permanent source, documentation, registry, or policy guardrails | Repository reads must be rooted at `CARGO_MANIFEST_DIR` |
| Architecture | Dependency direction, module boundary, and prohibited-import checks | Source inspection only; no external service |
| Performance | Repeatable workload regression threshold or soak invariant | Declared workload and generous threshold; no live market dependency for CI correctness |
| Boundary | Serialization, IPC, daemon/TUI, protocol-adapter, or public API boundary | Fake/in-memory/local socket fixtures; no OpenD requirement |
| Fixture | FixtureLoader, registry completeness, format, missing-data, and path policy | Must test both success and explicit failure without changing process CWD |
| Smoke | Fast startup/tool/script sanity and minimum composition-root checks | Must be runnable from arbitrary CWD where the tested tool promises that behavior |

Live OpenD acceptance is outside `cargo test`; it is selected and reported by the live acceptance harness. Live evidence never replaces deterministic CI tests.

## Fixture directory standard

Canonical root:

```text
tests/fixtures/
```

Rules:

1. Fixtures are grouped by stable domain (`config/`, `ipc/`, `opend/`, `persistence/`), not by phase number.
2. A fixture filename describes behavior or data shape.
3. `artifacts/` contains historical/runtime evidence and is never a required test input.
4. Generated output, logs, diagnostic captures, and mutable state do not belong in `tests/fixtures/`.
5. Each fixture is immutable test input. Tests needing mutation copy it into a `tempfile` directory first.
6. Obsolete fixtures are removed together with their registry entry and references.

## Fixture registry

`tests/fixture_registry.toml` is the source of truth for committed fixture files. Every entry declares:

- stable ID;
- path relative to `tests/fixtures/`;
- format;
- primary `fixture` category;
- owning test/workflow;
- purpose;
- external dependencies, which must be empty for `cargo test` fixtures.

The fixture governance suite fails when:

- a registered fixture is missing;
- an on-disk fixture is unregistered;
- a fixture uses a phase-number name;
- a test references a historical artifact as a fixture.

## FixtureLoader

The shared test loader is `tests/support/mod.rs`.

```rust
let fixture = FixtureLoader::new().require("config/relative_strength_overrides.toml");
```

`FixtureLoader`:

- anchors paths at `env!("CARGO_MANIFEST_DIR")/tests/fixtures`;
- accepts only relative paths;
- rejects parent traversal;
- produces an explicit missing-fixture failure containing the resolved path;
- never depends on process current working directory.

Hardcoded fixture paths such as `Path::new("artifacts/phase-...")` or `Path::new("tests/fixtures/...")` are forbidden. Tests use the loader; source/governance tests that inspect repository files use `CARGO_MANIFEST_DIR` directly because those files are not fixtures.

## Isolation rules

### Working directory

- Tests must not assume Cargo was launched from the crate root.
- Do not call `set_current_dir` in-process because Rust tests run concurrently and CWD is process-global.
- To verify arbitrary-CWD behavior, launch a child process with `.current_dir(...)`.

### Filesystem

- Mutable test files use `tempfile::TempDir` or another uniquely owned path.
- Fixed shared `/tmp` filenames are prohibited for new tests.
- Cleanup is owner-drop/RAII, not best-effort global cleanup.
- Missing and malformed file cases use an isolated temporary directory.

### Environment

- Tests must not require user environment variables.
- Environment-variable mutation is process-global and must be avoided or serialized through an existing governed helper.
- Configuration tests should pass explicit `AppConfigOverrides` where possible.

### Network and OpenD

- `cargo test` must not require internet, market state, OpenD, credentials, or a pre-existing daemon.
- Use fake clients, in-memory streams, temporary Unix sockets, and checked-in fixtures.
- Tests that bind sockets must bind an OS-assigned or unique temporary endpoint and own cleanup.
- External acceptance is reported separately and cannot silently skip required CI behavior.

## Relative-path policy

Allowed:

- production configuration defaults that intentionally remain relative and are tested as product behavior;
- repository source/document inspection rooted with `CARGO_MANIFEST_DIR`;
- fixture IDs passed to `FixtureLoader`.

Forbidden:

- fixture reads resolved from current working directory;
- required test inputs under `artifacts/`;
- phase-numbered fixture paths;
- implicit fallback when a required fixture is missing.

## Historical cleanup

The former `artifacts/phase-469/live/config.toml` test dependency is replaced by the registered domain fixture:

```text
tests/fixtures/config/relative_strength_overrides.toml
```

Historical artifacts remain evidence only. They no longer participate in `cargo test`.

## Adding a fixture

1. Choose a stable domain path under `tests/fixtures/`.
2. Add the immutable minimal input.
3. Add exactly one `tests/fixture_registry.toml` entry.
4. Read it through `FixtureLoader`.
5. Add success, malformed-data where applicable, and missing-fixture coverage.
6. Run `cargo test --test test_infrastructure_governance_tests` and full `cargo test`.
7. State Fixture and Test Infrastructure impact in the phase report.

## Required phase review

Every phase that changes tests, scripts, manifests, fixtures, temp resources, environment handling, or live gates must report:

- primary test category for new/changed targets;
- fixtures added/changed/removed and registry impact;
- whether CWD, environment, filesystem, network, OpenD, clock, or concurrency assumptions changed;
- isolation and cleanup strategy;
- focused and full-suite results;
- unavailable external gates, without claiming them as PASS.
