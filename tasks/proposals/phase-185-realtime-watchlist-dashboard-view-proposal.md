# Phase 185: Realtime Watchlist Dashboard View Implementation Proposal

## Problem statement

`GetWatchlistMarketDataView` already provides a read-only watchlist-derived market-data aggregate, but a client that wants to render a practical realtime watchlist or trading dashboard still needs multiple daemon calls to assemble a startup-ready screen:

- watchlist-derived market data
- daemon operational status
- last refresh visibility
- watchlist diagnostics
- partial-failure visibility
- subscription/feed-ownership safety evidence

That forces client-side fan-in for information the daemon already has. The next practical capability is a single read-only dashboard view that composes existing daemon data into one machine-readable payload without changing market-data semantics, subscription behavior, or refresh behavior.

## Current baseline behavior

Per `docs/daemon_operational_baseline.md`, `docs/post_baseline_change_governance.md`, and `docs/market_data_view_baseline.md`:

- `GetMarketDataView(symbols, periods)` is read-only.
- `GetWatchlistMarketDataView(group_name, periods)` is read-only.
- Neither command calls `EnsureSymbolFeeds`.
- Neither command calls `SubscribeEvents`.
- Neither command calls `RefreshWatchlist`.
- Neither command mutates subscription state, feed ownership, restored subscriptions, or `last_refresh`.
- Snapshot/basic quote uses `Qot_GetBasicQot = 3004`.
- Historical K-line uses `Qot_RequestHistoryKL = 3103`.
- Runtime market-state authority remains `Qot_GetMarketState = 3223`.
- Dedup uses full `Security` identity.
- No GUI/TUI/web UI, no local indicator calculation, no polling/retry loop.

Today a client can separately call:

1. `GetWatchlistMarketDataView`
2. `GetStatus`
3. optional watchlist/refresh-related endpoints

But there is no single daemon-side aggregate response intended for watchlist dashboard startup/rendering.

## Proposed behavior

Add a new read-only daemon/API aggregate view, recommended name:

```text
GetWatchlistDashboardView
```

This command should:

1. Reuse the existing watchlist-derived market-data path.
2. Optionally include a read-only daemon status summary.
3. Include dashboard diagnostics that make client rendering and operator troubleshooting easier.
4. Preserve existing market-data semantics and per-symbol/per-period partial-failure behavior.
5. Preserve all no-mutation guarantees.

This phase is proposal-only. No daemon runtime behavior changes are included here.

## Proposed user-facing daemon capability

A client should be able to issue one request at startup and receive:

- watchlist-derived market data for the selected group/all groups
- current daemon operational summary
- last refresh status visibility
- watchlist diagnostics already associated with watchlist-derived data
- dashboard-level diagnostics about what was included and whether any subcomponent failed

This reduces startup fan-in for a terminal/UI client without adding local computation, sorting, ranking, subscriptions, or refresh side effects.

## Exact IPC/API shape options

### Option A: Smallest useful shape

```rust
GetWatchlistDashboardView {
    group_name: Option<String>,
    periods: Vec<KlinePeriod>,
}
```

Response:

```rust
WatchlistDashboardView {
    market_data: WatchlistMarketDataView,
    daemon_status: DaemonStatus,
    diagnostics: WatchlistDashboardDiagnostics,
}
```

Pros:
- Simplest client contract.
- Always includes status.
- Good for startup/dashboard use.

Cons:
- Always serializes full `DaemonStatus` even when a client only wants market data.

### Option B: Optional status inclusion

```rust
GetWatchlistDashboardView {
    group_name: Option<String>,
    periods: Vec<KlinePeriod>,
    include_status: bool,
}
```

Response:

```rust
WatchlistDashboardView {
    market_data: WatchlistMarketDataView,
    daemon_status: Option<DaemonStatus>,
    diagnostics: WatchlistDashboardDiagnostics,
}
```

Pros:
- Small extension over existing watchlist view input.
- Lets thin clients skip status payload if not needed.
- Keeps phase scope minimal.

Cons:
- Slightly more branching in response handling.

### Option C: Mixed symbol/watchlist scope

```rust
GetWatchlistDashboardView {
    symbols: Option<Vec<Security>>,
    group_name: Option<String>,
    periods: Vec<KlinePeriod>,
    include_status: bool,
}
```

Pros:
- More flexible for custom dashboards.

Cons:
- Too broad for the next phase.
- Blurs explicit-symbol and watchlist-derived responsibilities.
- Raises unnecessary validation/questions for a minimal dashboard phase.

## Recommended IPC/API shape

Recommend **Option B** for Phase 185:

```rust
IpcRequest::GetWatchlistDashboardView {
    request_id: Option<u64>,
    group_name: Option<String>,
    periods: Vec<KlinePeriod>,
    include_status: bool,
}
```

Recommended response:

```rust
IpcResponse::WatchlistDashboardViewResult {
    request_id: Option<u64>,
    view: WatchlistDashboardView,
}
```

Recommended output types:

```rust
pub struct WatchlistDashboardView {
    pub market_data: WatchlistMarketDataView,
    pub daemon_status: Option<DaemonStatus>,
    pub diagnostics: WatchlistDashboardDiagnostics,
}

pub struct WatchlistDashboardDiagnostics {
    pub includes_status: bool,
    pub status_error: Option<String>,
    pub watchlist_symbol_count: usize,
    pub has_market_data_errors: bool,
    pub market_data_error_count: usize,
    pub last_refresh_status: Option<RefreshStatus>,
    pub watchlist_source: WatchlistMarketDataViewSource,
    pub group_name: Option<String>,
    pub group_found: bool,
}
```

Design notes:
- `market_data` remains the authoritative per-symbol data container.
- `daemon_status` is optional so the command can support lighter-weight callers.
- `diagnostics` exposes inclusion state and a few dashboard-friendly summary fields only.
- `last_refresh_status` is duplicated summary data for convenience only if the implementation chooses not to force clients to inspect `daemon_status`; alternatively, the recommended implementation may omit this duplication and require clients to read `daemon_status.last_refresh`. If duplicated, it must be copied read-only from existing daemon state, never recomputed.

## Affected files/modules

Expected implementation-phase touch points:

- `src/api/types.rs`
  - add `WatchlistDashboardView`
  - add `WatchlistDashboardDiagnostics`
- `src/api/mod.rs`
  - export new types
- `src/lib.rs`
  - export new public types
- `src/ipc/message.rs`
  - add `GetWatchlistDashboardView`
  - add `WatchlistDashboardViewResult`
- `src/ipc/handlers.rs`
  - add IPC handler
- `src/daemon/service.rs`
  - add `get_watchlist_dashboard_view()` read-only composition method
- `tests/ipc_tests.rs`
  - serde roundtrip tests
- `tests/daemon_tests.rs`
  - service behavior and no-mutation tests
- `tests/api_boundary_tests.rs`
  - architecture guard verifying no subscription/refresh calls
- `docs/market_data_view_baseline.md`
  - extend baseline docs after implementation acceptance
- `examples/`
  - optional acceptance probe for implementation phase only

## Existing data sources to compose

The dashboard view should compose existing daemon data only:

1. `GetWatchlistMarketDataView`
   - primary watchlist-derived market-data aggregate
2. `GetMarketDataView`
   - indirect underlying per-symbol snapshot + candle composition via delegation
3. `DaemonStatus`
   - read-only operational summary
4. latest `RefreshWatchlist` result
   - already exposed as `DaemonStatus.last_refresh`
5. watchlist diagnostics
   - from `WatchlistMarketDataViewDiagnostics`
6. feed ownership / auto-release summary if already exposed
   - include only if an existing read-only summary already exists in `DaemonStatus` or another accepted API shape
   - do not add new business semantics just for this phase

Recommendation: Phase 185 should not introduce a new feed-ownership detail model unless there is already a stable read-only summary field available for reuse. Keep the first dashboard phase minimal.

## Output model

Recommended machine-readable output:

```rust
pub struct WatchlistDashboardView {
    pub market_data: WatchlistMarketDataView,
    pub daemon_status: Option<DaemonStatus>,
    pub diagnostics: WatchlistDashboardDiagnostics,
}
```

Recommended dashboard diagnostics:

```rust
pub struct WatchlistDashboardDiagnostics {
    pub includes_status: bool,
    pub status_error: Option<String>,
    pub watchlist_symbol_count: usize,
    pub has_market_data_errors: bool,
    pub market_data_error_count: usize,
    pub watchlist_source: WatchlistMarketDataViewSource,
    pub group_name: Option<String>,
    pub group_found: bool,
    pub last_refresh_status: Option<RefreshStatus>,
}
```

Behavior expectations:
- `watchlist_symbol_count` should equal `market_data.symbol_count`.
- `market_data_error_count` should be a simple summary count of existing `MarketDataViewEntry.errors`; no new derived market analytics.
- `has_market_data_errors` is convenience-only.
- `status_error` should be populated only if status collection is explicitly requested and fails unexpectedly.
- If implementation uses direct in-process status composition, `status_error` should usually remain `None`.

Alternative minimal model:
- Omit `last_refresh_status` from dashboard diagnostics and require clients to inspect `daemon_status.last_refresh` when `include_status = true`.
- This is acceptable and may be preferable to avoid duplication.

## Diagnostics model

The dashboard should include read-only daemon diagnostics, not just raw market data.

Recommended diagnostics coverage:

- whether daemon status was requested/included
- whether daemon status retrieval succeeded
- watchlist source/group diagnostics propagated from `WatchlistMarketDataView`
- market-data partial error summary
- last refresh visibility, preferably through `DaemonStatus.last_refresh`
- startup feed status visibility through `DaemonStatus.startup_feed` when included
- subscription counts / lease state visibility through `DaemonStatus` when included

Recommendation:
- keep dashboard-specific diagnostics as summary/transport metadata
- keep detailed operational diagnostics in `DaemonStatus`
- keep detailed market-data failures in `WatchlistMarketDataView.view.results[*].errors`

## Read-only / no-mutation rules

`GetWatchlistDashboardView` must preserve all existing baseline invariants:

1. Must be read-only.
2. Must not call `EnsureSymbolFeeds`.
3. Must not call `SubscribeEvents`.
4. Must not call `RefreshWatchlist`.
5. Must not mutate the subscription table.
6. Must not mutate feed ownership.
7. Must not mutate restored subscriptions.
8. Must not mutate `last_refresh`.
9. Must not trigger startup feed acquisition.
10. Must not add polling or retry loops.
11. Must not compute local indicators or derived rankings.
12. Must not change `GetMarketDataView` or `GetWatchlistMarketDataView` semantics.

Recommended implementation pattern:
- delegate to `get_watchlist_market_data_view()`
- read `status()` if `include_status` is true
- package results
- return

## Partial failure behavior

Dashboard view must preserve partial results rather than collapse to global failure.

Recommended rules:

- request validation failure may return a normal top-level request error
- watchlist success-empty remains success-empty
- missing group remains success-empty with `group_found: false`
- per-symbol/per-period market-data errors remain in existing entry error lists
- daemon status retrieval issues, if any, are reported separately in dashboard diagnostics
- `market_data` should still be returned even if optional status retrieval fails
- no global failure unless request shape is invalid

Examples:

| Scenario | Expected behavior |
|---|---|
| market data succeeds, status included | full success |
| market data has partial per-period errors, status included | return dashboard with market-data errors preserved |
| market data succeeds, status omitted | return dashboard with `daemon_status = None` |
| status requested but fails unexpectedly | return `market_data`, `daemon_status = None`, `diagnostics.status_error = Some(...)` |
| empty watchlist | success-empty dashboard |
| missing group | success-empty dashboard with `group_found = false` |

## Runtime verification plan

For the implementation phase:

1. Normal daemon session:
   - call `GetWatchlistDashboardView { group_name: None, periods: [3m, 15m, 1h], include_status: true }`
   - verify dashboard payload contains watchlist data and daemon status
   - verify `subscription_count` unchanged before/after
   - verify `last_refresh` unchanged before/after
2. Optional second normal session:
   - call with `include_status: false`
   - verify `daemon_status = None`
3. Partial-failure verification:
   - use test doubles/unit coverage to prove status/market-data partial handling
4. No runtime mutation evidence:
   - confirm no `EnsureSymbolFeeds` or `RefreshWatchlist` call was needed
5. K-line verification:
   - same verified periods used by current baseline: 3m / 15m / 1h

This proposal-only phase does not require runtime verification because daemon behavior does not change.

## Tests/guards to add or update

Minimum proposed implementation-phase tests:

1. dashboard delegates to `get_watchlist_market_data_view`
2. includes daemon status summary when `include_status = true`
3. omits daemon status when `include_status = false`
4. preserves market-data partial errors
5. success-empty watchlist behavior
6. missing-group success-empty behavior
7. no subscription mutation
8. no feed ownership mutation
9. no restored-subscription mutation
10. no refresh mutation
11. no `EnsureSymbolFeeds`
12. no `RefreshWatchlist`
13. no `SubscribeEvents`
14. no local calculation fields
15. full `Security` identity preserved through delegated market data
16. serde roundtrip for request/response/types
17. no GUI dependency
18. dashboard architecture guard verifies no forbidden calls in method body

Recommended architecture guard pattern:
- brace-counted method-body scan matching Phase 182/183 guard style
- verify `get_watchlist_dashboard_view` contains `get_watchlist_market_data_view`
- verify it does not contain `EnsureSymbolFeeds`, `SubscribeEvents`, `refresh_watchlist_runtime`, `startup_feed_acquisition`, `restore_global_subscriptions`, or direct subscribe helpers

## Rollback/fallback considerations

Rollback is straightforward because the feature is additive.

If implementation needs to be reverted:
- remove `GetWatchlistDashboardView` request/response variants
- remove dashboard-specific types and handler/service method
- retain existing `GetWatchlistMarketDataView` baseline unchanged

Fallback for clients:
- call `GetWatchlistMarketDataView`
- call `GetStatus`
- merge results client-side

No config flag is required for the first implementation because the command is additive and read-only.

## OpenD official documentation references

None.

This proposal composes existing accepted daemon data and does not introduce new OpenD protocol IDs, field meanings, or request/response semantics. Existing authoritative protocol evidence remains unchanged:

- `Qot_GetBasicQot = 3004`
- `Qot_RequestHistoryKL = 3103`
- `Qot_GetMarketState = 3223`

## Explicit answers to required design questions

### 1. What problem does dashboard view solve beyond `GetWatchlistMarketDataView`?

It provides one startup-ready response containing both watchlist market data and daemon operational diagnostics. That gives extra value in four concrete ways:

- one response for client/UI startup
- market data plus daemon status in one payload
- watchlist diagnostics plus data diagnostics together
- easier terminal/client rendering with less client-side fan-in

It should not add synthetic calculations just to appear richer.

### 2. Should dashboard view include raw market data only, or also daemon diagnostics?

Include raw market data plus read-only daemon diagnostics.

Recommended diagnostics coverage:
- daemon status summary
- startup feed status
- last refresh status
- subscription counts / lease visibility
- watchlist diagnostics
- market-data partial errors

### 3. Should dashboard view calculate technical indicators?

No.

Do not calculate MA/EMA/RSI/MACD in this phase. Indicators should be proposed separately because they introduce local market-data calculation semantics that are explicitly out of scope here.

### 4. Should dashboard view sort, rank, or filter symbols?

No sorting, ranking, or derived filtering beyond explicit `group_name` selection and existing full-`Security` dedup behavior.

Do not add top movers, gainers/losers, or derived rankings in this phase.

### 5. Should dashboard view subscribe feeds or refresh watchlist?

No.

It must be read-only. If the client needs fresh watchlist membership, it should call `RefreshWatchlist` explicitly before requesting the dashboard view.

### 6. What inputs should the command accept?

Recommend the smallest useful Phase 185 input:

```rust
GetWatchlistDashboardView {
    group_name: Option<String>,
    periods: Vec<KlinePeriod>,
    include_status: bool,
}
```

This stays aligned with `GetWatchlistMarketDataView` while allowing clients to request a lighter payload if they do not need daemon status.

### 7. What should the output contain?

Recommended machine-readable output:

```rust
WatchlistDashboardView {
    market_data: WatchlistMarketDataView,
    daemon_status: Option<DaemonStatus>,
    diagnostics: WatchlistDashboardDiagnostics,
}
```

Detailed per-symbol/per-period errors should stay in `market_data.view.results[*].errors`.

### 8. How should partial failures be handled?

Preserve partial results.

- market-data errors stay per symbol/per period
- status retrieval errors are separate dashboard diagnostics
- watchlist success-empty remains success-empty
- no global failure unless request validation fails

### 9. What tests are required?

At minimum:

1. dashboard delegates to watchlist market-data view
2. includes daemon status summary if selected
3. preserves market-data partial errors
4. success-empty watchlist behavior
5. no subscription mutation
6. no feed ownership mutation
7. no refresh mutation
8. no `EnsureSymbolFeeds`
9. no `RefreshWatchlist`
10. no local calculation fields
11. full `Security` identity
12. serde roundtrip
13. no GUI dependency

Recommended additions:
- omits daemon status when `include_status = false`
- missing-group success-empty behavior
- no `SubscribeEvents`
- no restored-subscription mutation

### 10. What should the next implementation phase be called?

Recommended title:

```text
Phase 185: Realtime watchlist dashboard view implementation
```

Expected report path:

```text
reports/phase-185-realtime-watchlist-dashboard-view-report.md
```

## Explicit non-goals

Do not propose or implement:

1. GUI/TUI/web UI.
2. Local technical indicator calculation.
3. Top-mover/ranking calculations.
4. Strategy/backtest engine.
5. Order placement.
6. Account/trade API.
7. Polling/retry loop.
8. OpenD protocol guesses.
9. Subscription mutation as a side effect.
10. Implicit `RefreshWatchlist`.
11. Replacing `Qot_GetBasicQot = 3004`.
12. Replacing `Qot_RequestHistoryKL = 3103`.
13. Replacing `Qot_GetMarketState = 3223`.
14. Code-only symbol dedup.

## Report path

`reports/phase-185-realtime-watchlist-dashboard-view-report.md`

## Completion checklist

- [x] `code/AGENTS.md` read
- [x] Proposal reviewed
- [ ] Implementation complete
- [ ] Tests pass
- [ ] Quality gates pass
- [ ] Runtime verification documented
- [ ] Report written
- [ ] Changes committed
- [ ] `git status --short` clean
