# AGENTS.md

Contributors should also read `CONTRIBUTING.md` for the standing gates and
development loop.

## Project Scope

This repository is a Rust daemon/client project for MooMoo/Futu OpenD market-data access.

The current daemon responsibilities are:

1. Start `moo-daemon` and connect to configured OpenD.
2. Run `InitConnect`.
3. Load server-side custom groups / watchlist symbols from OpenD.
4. Build the startup candidate symbol universe from watchlist symbols plus persisted subscription intent.
5. Query authoritative OpenD market state with `Qot_GetMarketState = 3223` before startup auto-subscribe.
6. Startup auto-subscribe only symbols whose market state is `Open`.
7. Do not startup auto-subscribe `Closed` or `Unknown` symbols.
8. Serve IPC requests for status, subscriptions, snapshots, watchlist, and K-line views.
9. Fetch historical K-line data through `Qot_RequestHistoryKL = 3103` on `GetCandlesView` cache miss.
10. Keep manual IPC `SubscribeEvents` / `EnsureSymbolFeeds` as explicit user overrides.

Do not add GUI, TUI, web UI, local market-data calculation, background polling loops, or a second event stream.

## Project Structure

Key paths:

- `crates/moo-daemon-core/src/bin/moo-daemon.rs` — daemon entrypoint and startup orchestration.
- `src/bin/moo.rs` — diagnostics CLI (`moo doctor` / `moo probe`) for system self-inspection.
- `src/daemon/` — daemon service, lifecycle, runtime policy, fanout, subscription/cache behavior.
- `src/opend/` — OpenD protocol implementations and protocol-owned constants.
- `src/ipc/` — IPC request/response schema, frame codec, handlers.
- `src/api/` — public/client-facing MooClient API helpers.
- `src/config.rs` — runtime configuration and env defaults.
- `proto/` — OpenD protobuf files.
- `examples/` — runtime probes only; examples must not become production dependencies.
- `tests/` — integration and architecture guard tests.
- `docs/` — architecture decisions and daemon policy documents.
- `reports/` — phase/process reports; local working documents outside version control.
- `tasks/` — phase task specs.
- `scripts/` — validation harness (`validate.sh`), acceptance tooling, diagnostics.

## Crate Ownership and Test Placement (000S.13)

- `moo-tui-core` (`crates/moo-tui-core`) owns TUI application state, presentation
  models, layout/render preparation, client-side TUI runtime logic, and
  TUI-specific RS presentation. It depends on the root `moo` crate for
  service/client APIs and on `moo_domain`; the root `moo` crate does NOT depend
  on it. The `moo-tui` binary lives in `moo-tui-core`.
- `moo-market-data-service` (`crates/moo-market-data-service`) owns the
  MarketDataService core: Canonical Product registry, validation cache,
  Resident Session Cache, replay journal, the Canonical MinuteBar producer,
  and the quote/timeline/K1M/membership mirrors. It is pure cache/read (never
  fetches OpenD) and has no lifecycle/TUI dependency.
- `moo-subscription-runtime` (`crates/moo-subscription-runtime`) owns
  SubscriptionTable, FeedLeaseTable, reference counting, client-scoped cleanup,
  zero-client retention, and lease lifecycle (no TUI/lifecycle/MarketData/OpenD
  ownership).
- `moo-daemon-core` (`crates/moo-daemon-core`) owns daemon service state,
  OpenD-facing orchestration, daemon IPC handlers, and lifecycle support. It
  depends on the root `moo` crate, `moo-market-data-service`, and
  `moo-subscription-runtime`; the root does NOT depend on it; the `moo-daemon`
  binary lives there. New market-data tests go to `moo-market-data-service`;
  new subscription/lease tests go to `moo-subscription-runtime`; new
  lifecycle/IPC tests go to `moo-daemon-core`.
- Root `moo` (`src/`) owns shared API/config/client types, the RS pipeline,
  opend protocol helpers, and composition. It must not gain new TUI or daemon
  implementation modules.
- `moo_domain` owns pure domain data and contracts (e.g. `RSIntradaySnapshot`).
- New TUI tests go under `crates/moo-tui-core`; daemon tests stay in root
  `tests/`; domain tests exercise `moo_domain`; process/end-to-end tests stay
  root-level and limited; acceptance tests live in `--acceptance`.
- New narrow tests must not be added to the root package when a smaller owning
  package exists.
- The capability-migration program (000S.20-000S.27) is complete: all 8 IPC
  clusters are decoupled from `DaemonService` behind narrow capabilities, all
  registered implemented with complete provenance, and the architecture is
  frozen (000S.29). **Permanent governance** (000S.30):
  - `scripts/validate.sh --governance` (and the `--ci` governance step) runs
    the standing gate: every registry TOML must parse cleanly, and the
    governance suites must pass (capability budgets, module-size budgets,
    compile-graph registry consistency, provenance, IPC contract governance).
  - All capabilities remain implemented with complete provenance:
    `migration_phase`, `implementation_commit` (a real git object, not a
    placeholder), `implemented_date`, `evidence_report`, focused validation
    scope, and relink budgets, all recorded in
    `docs/architecture/capability_registry.toml`.
  - No new capability may be added without registry entry + provenance +
    measured fanout evidence; god capabilities are prohibited; IPC runtime may
    not depend on daemon-core; handler tests belong to owning capability
    clusters.
  - The standing pre-release gate is `scripts/validate.sh --full` (workspace
    full-fast + fixture integrity); `--acceptance` requires explicit real
    OpenD/TUI evidence.`
- Cross-crate shared contracts (DTOs/snapshots/publications) live in
  `moo_domain` or the model/protocol crates and are registered in
  `docs/architecture/domain_contract_registry.toml`. New interfaces require
  measured reverse-dependency reduction; god service traits are prohibited;
  handler tests belong to their owning compile cluster; new crates require a
  compile-graph registry entry.
- The root crate must never re-export moved crate types (re-export churn
  relinks the root test surface again).

## Daemon Lifecycle Commands (000S.10)

`moo-daemon` is a background service with binary-owned lifecycle commands. The
daemon process owns OpenD supervision, the MarketDataService, IPC socket,
resident caches, subscriptions, log lifecycle, graceful shutdown, and PID/lock/
runtime state. The TUI is connect-only and never starts or stops the daemon.

```bash
moo-daemon start                 # background service; returns after real IPC readiness
moo-daemon start --foreground    # foreground debugging
moo-daemon status                # running / stopped / degraded
moo-daemon stop                  # graceful shutdown, bounded, verified cleanup
moo-daemon restart               # graceful stop then readiness-confirmed start
moo-daemon logs [--tail N] [--follow]
```

Runtime state lives in `$XDG_RUNTIME_DIR/moo` (fallback `/tmp/moo-$UID`, mode
0700); logs in `$XDG_STATE_HOME/moo/logs/moo-daemon.log`. Overrides:
`MOO_DAEMON_RUNTIME_DIR`, `MOO_DAEMON_LOG_PATH`, `MOO_IPC_SOCKET_PATH`,
`--socket`, `--runtime-dir`, `--log-path`. PID safety verifies process
identity and start time before any stop/restart action; PID reuse can never
terminate an unrelated process. Duplicate starts are rejected without unlinking
an active socket; stale PID/socket state is recovered only after proof. See
`docs/daemon_lifecycle_commands.md` for the full operator contract, exit codes,
and failure matrix.

`scripts/start-daemon.sh` and `scripts/stop-daemon.sh` are thin wrappers around
`moo-daemon start`/`stop`; no shell-owned PID/readiness logic remains.
`scripts/run-local.sh` is a non-production development convenience only.

## Agent Workspace and Build Cache Policy

Agents must work only in the repository checkout itself (the git toplevel).
Git worktrees, detached temporary checkouts, copied repository trees, and
alternate `CARGO_TARGET_DIR` values are prohibited unless the user explicitly
approves them. The validation scripts enforce this with a checkout guard that
derives the checkout root dynamically from `git rev-parse --show-toplevel` and
fails when validation is launched outside the checkout root, from a linked
worktree, or with a redirected target directory (`MOO_VALIDATION_ALLOW_NONCANONICAL=1`
is the documented opt-in override).

Agents must work directly in this main repository checkout and preserve its existing `target/` directory. Do not create or use linked Git worktrees, temporary repositories, copied repository trees, `CARGO_TARGET_DIR`, or `--target-dir` for ordinary implementation or governed validation.

Cargo reuse is valid only when the canonical workspace path, pinned toolchain, target, features, lockfile, profile, and compilation environment are compatible. Artifact reuse never caches a command result: every required validation command still executes and Cargo fingerprinting decides freshness.

Before completion, record workspace type, worktree usage, Cargo target path/reuse status, consistency inputs, relevant timings, commit, and clean status in the phase report. Follow `docs/agent_workspace_policy.md` and `docs/agent_workspace_registry.toml`.

Validation modes (000S.9 / 000S.11):

```bash
scripts/validate.sh --focused <scope>   # during development (fast, selected tests)
scripts/validate.sh --full-fast         # local completion (offline, deterministic)
scripts/validate.sh --full              # once before every Phase completion commit
scripts/validate.sh --acceptance        # real OpenD/TUI/soak (explicit, never default)
scripts/validate.sh --ci                # deterministic CI/release pipeline validation
scripts/validate.sh --plan|--explain|--timings|--full --dry-run   # tooling
```

Workflow: `--focused` during development, `--full-fast` for local completion,
exactly one `--full` before every Phase completion commit, `--acceptance` only
for real-environment acceptance, and `--ci` for CI/release. Full-fast is the
deterministic offline gate: one format check, one strict all-target
all-features clippy step, one `cargo nextest run` (authoritative test runner),
one `cargo test --doc` (doctests), and `git diff --check`. Full adds fixture
integrity, a slow-test report, and the canonical-checkout guard. Real OpenD,
interactive TUI, soak, and long lifecycle work live only in `--acceptance` and
are never triggered by default validation. Do not stack overlapping full-suite
commands (`validate-full.sh` + `cargo nextest run` + `cargo test --no-run`)
unless a specific missing guarantee is being investigated; that duplicates the
complete test execution. Target intent is documented in
`docs/validation_target_taxonomy.toml` and `docs/validation_coverage_matrix.md`;
full and release coverage retain all registered Cargo targets.

## Run Commands

Start OpenD separately first, then run:

```bash
cargo run --bin moo-daemon
```

Useful env vars:

```bash
MOO_OPEND_HOST=127.0.0.1
MOO_OPEND_PORT=11111
MOO_IPC_SOCKET_PATH=/tmp/moo.sock
MOO_SUBSCRIPTION_STATE_PATH=data/subscriptions.json
MOO_WATCHLIST_BOOTSTRAP_MODE=CustomGroupsOnly
MOO_LOG_LEVEL=info
```

Run examples/probes:

```bash
cargo run --example <example_name>
```

Use examples only for diagnostics or runtime verification. Do not move probe-only assumptions into daemon production logic.

## Test and Quality Commands

Before completion, run all gates:

```bash
cargo fmt --check
cargo check
cargo test
cargo check --examples
cargo check --bins
cargo clippy --all-targets --all-features -- -D warnings
cargo tree -e normal | grep -Ei "iced|wgpu|winit" || true
```

Expected GUI dependency grep output is empty.

Test fixtures and isolation:

- committed fixtures live only under `tests/fixtures/` and are registered in `tests/fixture_registry.toml`;
- tests load fixtures through `tests/support::FixtureLoader`, never through CWD-relative or `artifacts/phase-*` paths;
- every integration test target is categorized in `tests/test_category_registry.toml`;
- `cargo test` must not require network, OpenD, credentials, user environment, or historical artifacts.

IPC contract changes:

- update `docs/ipc_contract_registry.toml` for every request/response/event variant change;
- classify compatibility and version impact under `docs/ipc_contract_governance.md`;
- preserve or add immutable JSON fixtures under `tests/fixtures/ipc/`;
- report encoded-size, error-contract, event-stream, and duplicate-DTO impact.

Domain model changes:

- update `docs/domain_model_registry.toml` for public API models or registered domain services;
- keep each business rule under one owner according to `docs/domain_model_governance.md`;
- do not place business calculations in IPC DTOs or renderer modules;
- classify identity, validation, ordering, units, calculation, and serialized compatibility impact.

Observability changes:

- register every metric/diagnostic owner in `docs/observability_registry.toml`;
- follow structured logging, error class, context, sink, and lifecycle rules in `docs/observability_governance.md`;
- keep domain models, IPC DTOs, and renderers free of diagnostic side effects;
- report metric, log-field, error-retryability, context, and sink-schema impact.

Security and data-safety changes:

- classify sensitive data and register local files in `docs/security_data_registry.toml`;
- follow credential, log, config, IPC, cache, file-permission, and dependency rules in `docs/security_governance.md`;
- never add credential/account fields to ordinary config, IPC DTOs, logs, diagnostics, fixtures, or persistence;
- use governed private atomic/append file helpers and report permissions, cleanup, redaction, validation, dependency, and advisory impact.

Release engineering changes:

- follow version, pinned-toolchain, locked-build, metadata, package, migration, rollback, and CI rules in `docs/release_governance.md`;
- update `docs/release_manifest.toml` when binaries, package files, metadata, gates, or migration surfaces change;
- use `scripts/release-check.sh` for pre-release validation and never claim signing or compatibility evidence not produced;
- report package/toolchain/lock/features, reproducibility, gates, artifacts/checksums, migrations, rollback, and release-build evidence.

Operational readiness changes:

- register health signals, recovery paths, backup items, and support evidence in `docs/operational_readiness_registry.toml`;
- follow lifecycle, diagnostics, backup/restore, maintenance, and incident rules in `docs/operational_readiness_governance.md`;
- keep readiness tools read-only except explicit checksum-verified backup/restore commands, and never collect config/state/preferences contents into support bundles;
- report health, recovery, cleanup, support-bundle safety, restore verification, maintenance/rollback, incident, and runtime limitations.

Performance benchmarking changes:

- update `docs/performance_benchmark_registry.toml` for benchmark, threshold, owner, workload, or hot-path changes;
- run `scripts/performance-benchmark.sh check --runs 5` and compare identical release-profile workloads against `docs/performance_baseline.json`;
- never optimize by intuition, best-of-one reporting, weaker correctness/tests, or silent threshold relaxation;
- report affected metrics/hot paths, workload/environment/samples, distributions, thresholds, CPU/RSS/allocations/clones/locks/tasks/channels, and observational metrics.

Architecture dependency changes:

- register every module/layer owner, external crate placement, cross-layer exception, and known SCC in `docs/architecture_dependency_registry.toml`;
- follow direction, isolation, cycle, coupling, and review rules in `docs/architecture_dependency_governance.md`;
- for refactoring, use `docs/architecture_refactoring_governance.md` and `docs/architecture_modularity_registry.toml`: capture before/after graph and line-count evidence, preserve owner clarity, do not create common/shared/utils dumping modules, and design IPC/SCC migrations before changing types;
- sequence modernization through `docs/architecture_modernization_roadmap.md` and `docs/architecture_modernization_registry.toml`; a roadmap entry is planning, not implementation authorization, and every future extraction must satisfy its prerequisites, safety evidence, focused tests, and rollback gate;
- never add or expand a cycle, move business policy into adapters/renderers/composition, or hide dependencies through re-exports/macros;
- report modules/layers/owners, edges/reasons, SCC impact, coupling/crates, responsibility/boundary impact, exceptions/removal, and graph/full tests.

If touching daemon architecture, also ensure relevant guard tests exist or are updated, especially:

- no GUI files/dependencies
- no daemon business hardcoding
- no raw protocol IDs in daemon service logic
- no `Qot_GetKL` daemon fetch-on-miss path
- no direct persisted-subscription restore bypassing market-state gating
- no OpenD errors converted to success-empty responses

## TUI Presentation Rules

Before creating renderer-local styling for any symbol/price/change list-style TUI view, audit and reuse `src/tui/presentation`. Compatible views must use the shared `presentation::list_row`, `selection`, `market_text`, `price_flash`, and `spacing` components as applicable. A panel-local implementation is allowed only for a materially incompatible layout contract; document the incompatibility and reason in the implementation report and review evidence. Do not introduce speculative abstractions, duplicate selection markers, semantic colors, flash styling, or spacing helpers. Preserve the presentation-only boundary: presentation code must not own groups, membership, subscriptions, daemon state, IPC, quote acquisition, or feature ownership.

## Code Style

- Rust code must pass `cargo fmt` and clippy with `-D warnings`.
- Keep daemon logic explicit and testable; avoid hidden side effects.
- Use structured result types for startup decisions. Prefer names like `SkipAutoSubscribe` over ambiguous `skip`.
- OpenD protocol constants belong in `src/opend/*`, not daemon service logic.
- Runtime policy belongs in `src/daemon/runtime_policy.rs` or a dedicated policy module, not scattered across service/lifecycle.
- Config defaults belong in config/lifecycle config structs and must be env-overridable when operational.
- IPC request parameters are passthrough unless there is an explicit safety/limit rule already defined.
- Runtime probes must print enough evidence to distinguish OpenD protocol errors, daemon service errors, IPC errors, and valid empty-data responses.

## Official API Information Rule

When protocol IDs, OpenD fields, enum meanings, API support, version differences, or request/response shapes are unclear, do not guess.

Required process:

1. Check MooMoo/Futu official OpenD documentation or verified project proto/source evidence.
2. Put the confirmed value in the phase task spec.
3. Add or update docs/tests so the same uncertainty cannot reappear.

Before declaring an official Moomoo protocol or proto missing:

1. Inspect the current full `proto/` directory.
2. Inspect `docs/moomoo-proto-baseline.md` and `docs/opend_protocol_ids.md`.
3. Inspect Git history.
4. Verify the installed official Proto package version and hash manifest.
5. Verify the current OpenD version through runtime evidence.
6. Consult the current official documentation/package.

A stale report or old file listing is not sufficient evidence that a protocol is unsupported.

Known current protocol decisions:

- `Qot_RequestHistoryKL = 3103` is the daemon primary historical K-line path.
- `Qot_GetMarketState = 3223` is the authoritative startup market-state source.
- `Qot_GetKL = 3110` is legacy/non-primary and must not be used by daemon fetch-on-miss.

## Daemon Hardcoding Rules

Daemon production code must not hide business values in service/lifecycle logic.

Forbidden in daemon service/lifecycle production logic:

- hardcoded symbols such as `AAPL`, `NVDA`, `MSFT`
- hardcoded custom group names
- hardcoded calendar years or date ranges
- raw OpenD protocol ID literals
- hardcoded market/session assumptions in generic paths
- hardcoded market hours outside policy modules
- hardcoded timezone offsets outside policy modules
- hardcoded paths outside config defaults
- hardcoded account/user IDs
- hardcoded periods/limits that override client request intent
- polling/retry loops in request paths unless explicitly specified and tested

Allowed only when clearly scoped:

- protocol IDs in `src/opend/*`
- policy constants in policy modules with tests and docs
- config defaults in config/lifecycle structs
- domain constants in conversion helpers
- test fixtures under tests or `#[cfg(test)]`

## Market-State and Subscription Rules

Startup feed acquisition must follow this order:

```text
load config
connect OpenD
InitConnect
load custom groups / watchlist symbols
load persisted subscription intent
union + dedup candidate symbols
query Qot_GetMarketState = 3223
subscribe only Open symbols
skip auto-subscribe for Closed / Unknown symbols
start IPC server
```

Persisted subscriptions are candidate intent only. They must not directly create active startup subscriptions before market-state gating.

Manual user actions remain allowed:

- `SubscribeEvents`
- `EnsureSymbolFeeds`
- explicit client requests

`SkipAutoSubscribe` means only that startup did not create a live feed. It does not remove the symbol, block manual subscription, or block historical K-line access.

## K-Line Rules

Daemon `GetCandlesView` behavior:

- Cache hit: return cached bars without OpenD fetch.
- Cache miss: fetch through `Qot_RequestHistoryKL = 3103`.
- OpenD fetch success with bars: return bars and populate cache.
- OpenD fetch success with zero bars: return a valid empty view only if OpenD returned success.
- OpenD fetch error: return failed/error status. Never convert OpenD errors into `Ok + empty bars`.

`GetCandlesView` must not require prior `EnsureSymbolFeeds`.

## Prohibited Changes

Do not:

- add GUI/TUI/web replacement
- add GUI dependencies such as `iced`, `wgpu`, `winit`
- compute official market data locally
- invent prices, candles, market states, or timestamps
- create a second event stream
- add polling/retry loops without explicit task requirement
- let OpenD protocol failures become silent success-empty responses
- rely on guessed protocol IDs
- bypass market-state gating during startup auto-subscribe
- turn probe-only code into daemon production behavior

## Frozen Product Architecture and Ownership Migration

The Product architecture is frozen. Every externally meaningful resource is a
Product in exactly one of these layers:

```text
Raw Data -> Canonical Data -> Derived Data -> Presentation Data
```

- Raw products preserve source facts; Canonical products normalize identity and
  market/session semantics; Derived products are reproducible calculations;
  Presentation products are client-local views/layout/raster data.
- Every Product used for cache, snapshot, event, interest, replay,
  synchronization, or persistence requires a stable `ProductId` and
  `ResourceRevision`. Product identity includes represented date/session and
  interval where applicable; revisions must fence epoch, generation, sequence,
  and correction ordering.
- Derived `RS1m` is cacheable, never primary, and reproducible from Canonical
  MinuteBar Products. Rendering remains client presentation work.
- Never cross layers by putting source acquisition in presentation, business
  calculation in IPC DTOs, or rendering policy in canonical/derived products.

Product authority migration is staged and evidence-driven:

1. **Dual-run:** mirror legacy-authoritative data into bounded Product state.
2. **Shadow:** compare Product data/output with legacy on every eligible path;
   do not return Product data to clients.
3. **Pilot:** an explicit, disabled-by-default capability/feature gate may
   select Product data only after exact identity/date/revision/payload
   validation.
4. **Legacy fallback:** any miss, stale or incompatible revision, date/session
   mismatch, validation failure, or output mismatch automatically returns the
   legacy result and records bounded diagnostics.
5. **Promotion:** no Product cache/read/indicator authority promotion without
   sustained dual-run equivalence plus approved replay and real live-session
   evidence, including reconnect, correction, rollover, and
   latest-completed-session behavior.

Compatibility, registry, cache, bootstrap, shadow, and pilot phases are
zero-production-behavior-change phases unless the task explicitly authorizes a
narrow gate. Preserve typed IPC compatibility, daemon/TUI lifecycle, legacy
ownership, and RS1m behavior by default. Do not use a pilot as justification
for broad refactoring or authority transfer.

All caches, queues, tasks, subscriptions, replay buffers, and metric label
cardinality must be explicitly bounded. No unbounded map/queue/task loop,
subscription fanout, or user/symbol-derived metric label set is acceptable.

## Testing, Regression, and Evidence Rules

- Start behavior fixes with a failing regression test when feasible; first
  demonstrate the defect/contract, then implement the smallest evidence-backed
  change.
- Measure and inspect before optimizing. Do not optimize by intuition, a
  best-of-one result, weakened tests, or silent threshold relaxation.
- Run focused tests while iterating, then every task-required validation and
  the canonical full validation entry point before completion. `cargo nextest
  run` is required when installed and requested by the phase.
- The final suite must have **zero failures and zero warnings**. Historical,
  flaky, environmental, ignored, or pre-existing failures may not be deferred
  or classified away. Reproduce and resolve them, or report the phase as not
  complete.
- New `tests/*.rs` files must be registered in
  `tests/test_category_registry.toml`; fixture, IPC, domain, governance, and
  line-count registries must be updated when their governed surface changes.
- Runtime acceptance evidence is authoritative when required. Synthetic unit
  tests, screenshots, or logs do not substitute for an explicitly required
  OpenD/live/replay workload. Never fabricate replay, market, timing, or
  performance evidence.

## Performance and Profiling Rules

When performance, latency, allocation, CPU, RSS, contention, redundant work,
or a runtime budget is involved:

1. establish a baseline and workload before changing code;
2. use `docs/performance/runtime_budget.toml` and governed benchmark baselines
   where applicable;
3. use installed standard tools before ad hoc profilers when available:
   `perf`, `flamegraph`, `samply`, `strace`, `sysstat`/`pidstat`, `bpftrace`,
   `hyperfine`, `cargo-nextest`, `cargo-bloat`, `cargo-expand`, and
   `cargo-llvm-lines`;
4. record command, workload, environment, limitations, samples/distribution,
   CPU/RSS/latency, and relevant redundant-work counters in the completion
   report;
5. report host-policy/tooling blocks honestly (for example `perf` permissions)
   and use an available approved alternative; do not claim unavailable evidence.

No measurable regression may be hidden by changing the workload, accepting
fewer correctness checks, or enabling a gate only for measurement.

## Repository Hygiene and Reporting

Do not commit credentials, tokens, account identifiers, private market data,
machine-specific paths/configuration, local socket/state files, generated
artifacts, temporary profiling output, traces, logs, screenshots, or replay
inputs unless a governed task explicitly authorizes a sanitized fixture.
`config/moo.toml` and `.env` are local/ignored; use committed example templates
only. Audit `git status`, tracked artifacts, ignored local config, and unrelated
modifications before committing. Never discard legitimate user work without
explicit approval.

Every implementation phase must write a complete report under `reports/` with:
objective/status, design/authority boundaries, tests and exact validation
results, runtime/replay/live evidence or honest limitations, performance impact,
compatibility/migration safety, cleanup, commit, remaining risks, and exit
assessment. Use the exact task-required report filename when supplied;
otherwise use the standard phase naming convention below.

## Completion Standard

A phase is complete only when all are true:

1. Required code/docs/tests are implemented.
2. Runtime verification requested by the task is performed and reported.
3. All quality gates pass with zero failures and zero warnings.
4. Changes are committed.
5. `git status --short` is clean after the completion commit.
6. A report is written under `reports/`.
7. Final response includes:
   - completion classification
   - commit hash
   - report path
   - quality gate summary
   - runtime verification summary
   - final `git status --short`

Default report path format (unless the task supplies an exact filename):

```text
reports/phase-XXX-<short-topic>-report.md
```

## Review Standard

When reviewing an agent result:

- Do not accept claims without report evidence.
- Check whether the report proves runtime behavior, not just compilation.
- Treat `PARTIAL`, `BLOCKED`, or `Known remaining risks` as inputs for the next phase.
- If the agent guessed protocol/API details, stop and verify official information before issuing the next task.
- If the report says a provider/helper is "available" but not wired into the daemon behavior, classify as `PARTIAL`.
- If the report says the daemon logs a decision but does not enforce it, classify as `PARTIAL` or `NEEDS FIX`.
- If persisted state can bypass startup gating, require reconciliation before accepting startup-subscription behavior.
- If a bug is fixed only by env override without determining the correct official path, do not accept as resolved.
- After each review, generate the next phase task `.md` directly when follow-up work remains.
- Every next phase task must require a `reports/` report file and final commit/hash/status evidence.

## Source file size governance

- Prefer production source files to stay at or below 400 lines.
- New production source files must stay at or below 400 lines unless a phase report documents a temporary exception, why the exception is necessary, and the follow-up split plan.
- Existing files above 400 lines are technical debt and must not grow without explicit justification.
- Refactor phases must reduce oversized files and keep new extracted modules cohesive.
- Do not split files mechanically if it damages ownership, layering, behavior, or correctness; preserve behavior first, then reduce size safely.
- Phase reports for phases that touch oversized files must include old and new line counts.
