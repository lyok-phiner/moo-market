# Phase 308 Post-Refactor Runtime Regression Report

## Summary

Phase 307 startup, live IPC, reconnect, and shutdown behavior was validated against the local OpenD 10.8 process with isolated configuration, IPC socket, and persistence state. The validation exposed one prohibited core-path behavior: registering a core BasicQuote lease also performed a one-shot `GetBasicQot` cache fill. Core registration now subscribes only; initial TUI values remain cache-only `GetSymbolView` reads and ongoing values remain push-driven. Code inspection also found that each IPC session's event-forwarder task had no explicit owner; it is now session-owned and aborted on disconnect. No product feature was added.

## Baseline commit

- Required baseline: `bc8929a` (`phase-307 clarify architecture boundaries`)
- Observed baseline: `bc8929a81f6bcda32ee17f1e7ffe974d0e041b98`
- Initial status: clean

## Runtime environment

**Real runtime observation**

- OpenD executable: `/home/phiner/app/openD/OpenD`
- Listening endpoint: `127.0.0.1:11111`
- OpenD server version from InitConnect: `10.8`
- Proto version: `1008`
- Isolated config: `/tmp/moo-phase308/moo.toml`
- Isolated IPC socket: `/tmp/moo-phase308/moo.sock`
- Isolated persistence: `/tmp/moo-phase308/subscriptions.json`
- Core symbols: `US.SPY`, `US.QQQ`, `US.IWM`, `US.IWB`, in that order
- Watchlist validation was non-mutating (`MOO_ENABLE_WATCHLIST_WRITE` default false). The loaded custom group had `US.GTLB` and `US.NOW`.
- Validation time was US after-hours; official market state classified Watchlist candidates as closed/AfterHours. Live BasicQuote values nevertheless arrived through explicit TUI leases.

## Startup sequence evidence

**Real runtime observation**

The daemon logged, in order:

1. resolved TOML/environment configuration;
2. successful OpenD InitConnect;
3. custom-group Watchlist load (`groups=1`, `items=2`);
4. market-state-gated startup acquisition;
5. four core-symbol BasicQuote subscriptions;
6. push router startup;
7. five delayed-unsubscribe drain tasks;
8. IPC socket readiness.

The second post-fix startup recorded exactly four `QuoteSub` requests and zero `QuoteGetBasicQot` requests before IPC readiness.

**Automated test**

Architecture, config precedence, lifecycle, IPC, and daemon suites passed.

## Core symbols evidence

**Real runtime observation**

- Resolved order was SPY, QQQ, IWM, IWB.
- Each core symbol created one BasicQuote subscription.
- Post-fix startup count: `opend_subscribe_requests=4`, `opend_get_basic_quote_requests=0`.
- TUI startup issued one `GetSymbolView` per core symbol. Two TUI runs produced eight total calls, four per run.
- No Snapshot request appeared.

**Automated test**

Core rendering, cache-only boundary, push refresh, membership-reload survival, and core/session ownership tests passed.

**Code inspection**

`register_core_symbols` now uses the existing lease/subscription implementation with cache refresh disabled. This preserves deduplication and subscription ownership while removing the prohibited alternate quote request from the core path.

## Watchlist evidence

**Real runtime observation**

- Watchlist membership loaded from a real OpenD custom group with two symbols.
- `moo-tui --live-probe` completed twice against the running daemon.
- Probe 1: `live_events=1`, `reconnects=0`, `non_monotonic=0`.
- Probe 2: `live_events=2`, `reconnects=0`, `non_monotonic=0`.
- Session cleanup scheduled delayed release for only the Watchlist-owned GTLB/NOW leases.

**Automated test**

Live-First Pending-to-Live behavior, membership marker behavior, selected-detail Watchlist ownership, reload, lifecycle, and soak suites passed.

## Overlap/deduplication evidence

**Automated test**

`core_and_session_ownership_share_one_effective_subscription` and duplicate/second-owner feed tests passed. They prove that CoreSymbols plus a session owner results in one effective upstream subscription and that releasing the session owner retains the core owner.

**Code inspection**

The post-fix core path still enters the same `FeedLeaseTable`; it changes only whether a missing cache triggers `GetBasicQot`. Deduplication behavior is unchanged.

## Rank evidence

**Automated test**

The period-rank and architecture suites passed, including:

- US five-minute descending Top50 request;
- official inclusive Price >= USD 10 request filter;
- official `all_count` presentation;
- five-second refresh constant;
- single-flight/selection reconciliation by full `Security` identity;
- no Snapshot, polling, local five-minute return, automatic Watchlist mutation, or rank-owned detail/feed path.

**Code inspection**

No rank production code changed in Phase 308.

## TUI reconnect evidence

**Real runtime observation**

The daemon remained running while two separate real `moo-tui --live-probe` processes connected and exited. The second process again made exactly four core cache reads and successfully received live Watchlist events. Existing pending delayed unsubscribes were cancelled rather than creating duplicate upstream subscriptions.

**Automated test**

`live_session_reconnects_and_reensures_visible_basic_quote_leases`, one-ensure-per-visible-symbol, live lifecycle, and soak tests passed.

**Code inspection and fix**

The IPC event forwarder was previously detached. An `EventForwarder` owner now lives for the duration of `read_loop`; dropping the session aborts the task. Repeated `SubscribeEvents` remains idempotent, and a lagged broadcast resumes the same consumer with a structured warning rather than creating another consumer.

## Shutdown evidence

**Real runtime observation**

SIGTERM with prior active live subscribers produced:

- termination signal received;
- all five drain tasks stopped;
- persistence succeeded (`/tmp/moo-phase308/subscriptions.json`);
- socket removed;
- process exited;
- shutdown complete logged.

**Automated test**

Drain-loop shutdown, active subscriber cleanup, disconnect behavior, and lifecycle suites passed. The timeout/abort branch remains unchanged in `stop_drain_task` and is exercised by existing timeout semantics plus full lifecycle coverage.

## Request/event counts

Counts from the first real daemon/TUI reconnect run (before the core-path correction) and the clean post-fix startup are distinguished below.

| Counter | Real reconnect run | Post-fix clean startup |
|---|---:|---:|
| Core `QuoteSub` | 4 | 4 |
| Watchlist `QuoteSub` | 2 effective symbols; reconnect reused pending subscriptions | 0 (no TUI connected) |
| Core `QuoteGetBasicQot` | 4 (defect found) | 0 |
| Watchlist `QuoteGetBasicQot` | 2 initial cache fills | 0 |
| `GetSymbolView` | 8 total, 4 per TUI startup | 0 |
| Snapshot requests | 0 | 0 |
| TUI live events reported | 1 then 2 | n/a |
| Session cleanup events | 16 across request/live sessions | 0 |
| Drain task completions | 5 | 5 |

No duplicate overlap subscription was found by automated ownership tests. No Snapshot call was observed. The remaining Watchlist `GetBasicQot` calls are the existing explicit live-session cache-fill path, not the corrected core path.

## Deferred architecture debt review

### DaemonRuntimeConfig migration

**Code inspection:** unified TOML owns OpenD, IPC, persistence, logging, and core symbols. Legacy runtime-only Watchlist/drain settings still have one environment parser and no demonstrated duplicate source. Migration was deliberately not performed.

### Lock and task ownership

**Code inspection:** no new await-under-service-lock defect or session cleanup race was demonstrated. One concrete task-ownership debt was fixed: the IPC event forwarder is now session-owned. Broadcast lag handling is bounded by the existing broadcast channel and no longer silent.

### TUI state organization

No ownership bug, duplicate authority, reload inconsistency, or testability issue justified another split. No TUI module restructuring was performed.

### Public API compatibility

Repository examples, tests, and documentation use `moo::config::{parse_core_symbols, DEFAULT_CORE_SYMBOLS}` or configuration APIs; no dependency on the removed daemon-layer exports was found. The crate's supported public surface is its client/domain/config API, not duplicate daemon re-exports. They were not restored.

## Issues found

1. Core-symbol registration performed prohibited `GetBasicQot` cache fills after subscribing.
2. IPC event-forwarder tasks were detached from explicit session ownership.
3. Broadcast lag was silently ignored.

## Fixes implemented

- Added an internal core registration mode that acquires/subscribes BasicQuote without cache polling.
- Added session-owned `EventForwarder` cleanup.
- Added structured lag warning while retaining the same consumer.
- Added the verified runtime sequence to `docs/architecture.md`.

## Changes deliberately deferred

- Unified TOML migration for all legacy runtime environment settings.
- Broad lock/task refactoring without failing tests or runtime evidence.
- Further TUI state decomposition.
- Public API restoration of removed daemon-layer core-symbol exports.
- Additional product behavior or Watchlist mutation.

## Tests

Evidence includes the full Rust test suite and targeted architecture, lifecycle, IPC, protocol, rank, rendering, live refresh, live lifecycle, and live soak suites. Core/session deduplication and cache-only `GetSymbolView` remained covered.

## Quality gates

Passed:

- `cargo fmt --check`
- `cargo check`
- `cargo test`
- `cargo check --examples`
- `cargo check --bins`
- `cargo clippy --all-targets --all-features -- -D warnings`
- all task-specified governance/architecture/hardcoding/artifact/protocol/IPC/live/render tests
- `git diff --check`
- GUI dependency scan (no `iced`, `wgpu`, or `winit` output)

The line-count gate initially caught a temporary in-module test addition that pushed runtime.rs above 400 lines; that addition was removed, the production file returned below the limit, and the gate passed.

## Final commit hash

Implementation/report commit before final report metadata update: `02ee0203738687e49dd8bd07921aa4fbf1047900` (`phase-308 close runtime regressions`). The repository HEAD after the metadata-only follow-up is reported in the completion response.

## Final git status

Clean after commit.
