# Runtime Performance and Architecture Governance

## Purpose

Every phase that changes a startup path, render path, IPC/OpenD path, task/channel/lock lifecycle, cache, or expected workload must include performance evidence and architecture-governance validation.

## Baseline metrics

The in-process metrics owner is `src/performance.rs`. Metrics use monotonic `Instant` durations and bounded aggregate summaries rather than per-event log spam.

| Metric | Workload | Default regression threshold | Correctness condition |
|---|---|---:|---|
| Startup first frame | One initial TestBackend draw before IPC startup | 100 ms in focused test | Loading UI rendered without network |
| Frame render | 200 draws of a representative loading frame | median/average under 20 ms; max under 100 ms | No panic and stable buffer geometry |
| Startup data ready | Initial background membership + secondary loads | Measure in target environment; no universal CI network threshold | Main thread remains responsive |
| First live quote | Process start to first accepted quote | Measure in target environment | Event belongs to current generation |
| IPC round trip | Typed request/response exchange | Report p50/max from representative fixture or runtime | Response type and request identity valid |
| OpenD connect | TCP connect completion | Report separately from InitConnect | No credential logging; error preserved |

Thresholds are intentionally generous for shared CI and are not product SLOs. A phase may tighten them with three-run evidence but must not silently relax them.

## CPU and memory baseline

Use the reproducible helper:

```bash
scripts/measure_phase010.sh [pid]
```

It records:

- Rust/Cargo versions and target directory;
- repeated focused render-test duration;
- process RSS/VSZ and CPU when a PID is supplied;
- Cargo build/test timings without `cargo clean`.

CPU and RSS depend on terminal size, symbol count, market traffic, and allocator. Reports must include those workload parameters. No absolute memory claim is valid without them.

## Allocation and clone review

For hot paths, review at minimum:

- per-frame `clone`, `format!`, `collect`, and temporary `Vec` creation;
- per-event cloning of complete models or histories;
- repeated canonicalization that can be cached outside render;
- unbounded channel queues retaining cloned payloads.

Optimization requires measured evidence. Do not introduce caches or unsafe code solely to remove small clones.

## Lock governance

- TUI render and input code must not acquire Tokio locks or perform network/filesystem I/O.
- A lock guard must not cross unrelated `.await`, network I/O, filesystem I/O, sleeps, or channel backpressure.
- Clone immutable handles/state, release the guard, then await slow work.
- New locks require an owner, invariant, ordering, cancellation analysis, and tests.

The executable guardrails in `tests/runtime_performance_governance_tests.rs` scan critical render/TUI paths and known lock-sensitive patterns. Static scanning is a backstop, not proof for arbitrary syntax; code review remains mandatory.

## Task and channel lifecycle

Every spawned task/worker must document or encode:

- owner and lifetime (process/session/request);
- cancellation or completion path;
- stale-result identity/generation behavior;
- closed/full/lagged channel behavior;
- whether the channel is bounded and why;
- error observation.

Detached process-lived work without cancellation is forbidden.

## Daemon / TUI boundary impact

Every future phase report must include a `Daemon / TUI Boundary Impact` section and answer:

- whether a new cross-boundary dependency was added;
- whether the IPC contract changed;
- whether responsibility moved between daemon and TUI;
- whether business logic was duplicated;
- whether any direct OpenD call was introduced outside the daemon supervisor/adapter boundary;
- whether daemon and TUI independent lifecycles remain intact.

Permanent direction: `TUI -> IPC Contract -> Daemon -> OpenD`. TUI owns interaction, page state, rendering, non-blocking IPC presentation workflows, and display-only derivation. Daemon owns OpenD sessions/recovery, subscriptions, leases, raw market normalization, caches, persistence, resource policy, and recoverable upstream retries. IPC DTOs contain domain/view data, never terminal widgets or colors.

The executable boundary suite is `tests/daemon_tui_boundary_governance_tests.rs`.

## State Ownership Impact

Every future phase report must include a `State Ownership Impact` section and answer:

- whether business state was added or changed;
- the single owner and writer;
- whether a cache was added or changed and its invalidation policy;
- whether daemon/TUI retain duplicate values and why any TUI copy is presentation-only;
- whether the refresh/update direction changed;
- whether lifetime, generation, persistence, or disposal changed.

The permanent inventory and executable declaration registry are in `docs/state_ownership_governance.md` and `tests/state_ownership_governance_tests.rs`.

## Phase checklist

A future phase must answer:

1. Which baseline metrics can change?
2. What representative workload was measured?
3. What are before/after values over at least three runs?
4. Are frame/startup/network waits separated?
5. Did CPU, RSS, allocations, clones, lock duration, task count, or channel pressure change?
6. Which correctness tests prove the optimization is behavior-preserving?
7. Did `cargo fmt`, check, denied-warning Clippy, focused performance tests, architecture tests, and required broader tests pass?
8. Are unavailable external gates and residual risks reported honestly?

## Prohibited shortcuts

- arbitrary sleep-based performance tests;
- deleting tests or weakening correctness assertions;
- reporting best-of-one measurements;
- using `cargo clean` output as daily incremental-build improvement;
- renderer network/file I/O;
- holding broad locks across slow awaits;
- making external profilers or caches mandatory for correctness.
