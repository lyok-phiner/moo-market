# Phase 181: Watchlist Market Data View — Architecture Proposal

## Problem statement

Phase 178/179 implemented `GetMarketDataView(symbols, periods)` which requires the client to provide explicit symbols. A client building a real-time watchlist screen must first call `GetWatchlistView` to get the current symbol list, then call `GetMarketDataView` with those symbols. This two-step process is awkward and racy — the watchlist may change between the two calls.

A single aggregate `GetWatchlistMarketDataView` command would:
1. Derive symbols from the current daemon watchlist/custom group snapshot
2. Return per-symbol snapshots and candles for requested periods
3. Eliminate the two-step roundtrip and inter-call race condition

## Current baseline behavior

1. `GetWatchlistView` — returns watchlist/custom group symbol list.
2. `GetMarketDataView(symbols, periods)` — returns per-symbol snapshot + candles for explicit symbols.
3. `RefreshWatchlist` — refreshes watchlist from OpenD (requires explicit call).
4. No command combines watchlist reading with market-data fetching.
5. All existing commands are read-only and do not mutate subscription/ownership state.

## Proposed user-facing daemon capability

A new IPC command `GetWatchlistMarketDataView` that:
1. Reads symbols from the current daemon watchlist/custom group snapshot (no OpenD refresh)
2. For each symbol, returns snapshot (basic quote) and K-line candles for requested periods
3. Returns structured results per symbol with partial-failure support

The command is read-only. It does not subscribe, unsubscribe, refresh watchlist, or calculate indicators.

## IPC/API shape options

### Option A: All-watchlist, no group selection

```rust
IpcRequest::GetWatchlistMarketDataView {
    request_id: Option<u64>,
    periods: Vec<KlinePeriod>,
}
```

Returns data for all current watchlist symbols (as determined by the daemon's current watchlist snapshot configuration).

### Option B: Named group

```rust
IpcRequest::GetWatchlistMarketDataView {
    request_id: Option<u64>,
    group_name: String,
    periods: Vec<KlinePeriod>,
}
```

Returns data only for symbols in the specified custom group.

### Option C: Optional group filter

```rust
IpcRequest::GetWatchlistMarketDataView {
    request_id: Option<u64>,
    group_name: Option<String>,  // None = all watchlist symbols
    periods: Vec<KlinePeriod>,
}
```

### Recommended: Option C (optional group filter)

**Rationale**:
- Default (`group_name: None`) returns all watchlist symbols — simplest for full-watchlist screens.
- Optional group filter allows scoped queries for specific custom groups.
- No breaking API change needed to add group support later.
- Consistent with existing IPC patterns (e.g., `force_refresh: Option<bool>`).

## Recommended IPC/API shape

```rust
pub enum IpcRequest {
    // ... existing variants ...
    GetWatchlistMarketDataView {
        request_id: Option<u64>,
        group_name: Option<String>,
        periods: Vec<KlinePeriod>,
    },
}

pub enum IpcResponse {
    // ... existing variants ...
    WatchlistMarketDataView {
        request_id: Option<u64>,
        view: MarketDataView,
        symbol_count: usize,
        diagnostics: WatchlistMarketDataViewDiagnostics,
    },
}

pub struct WatchlistMarketDataViewDiagnostics {
    pub watchlist_source: WatchlistSnapshotSource,
    pub total_candidates: usize,
}
```

## Affected files/modules

| File | Change |
|---|---|
| `src/ipc/message.rs` | Add request + response variants. |
| `src/ipc/handlers.rs` | Add handler calling service method. |
| `src/daemon/service.rs` | Add service method that reads watchlist snapshot + calls existing `get_market_data_view()`. |
| `src/daemon/mod.rs` | Export new types if needed. |
| `src/client.rs` | Add client helper if desired. |
| `tests/daemon_tests.rs` | Add service-level tests. |
| `tests/ipc_tests.rs` | Add serde roundtrip tests. |
| `examples/` | Add or update probe. |

## Existing data sources to compose

| Data | Source |
|---|---|
| Watchlist/custom group symbols | `inner.watchlist_snapshot.items` (in-memory, set by startup or explicit RefreshWatchlist) |
| Per-symbol snapshot | `get_snapshot()` → existing `GetSnapshot` path |
| Per-symbol candles | `candles_view()` → existing `GetCandlesView` path |
| Diagnostics | Watchlist source config (`WatchlistBootstrapMode`, `WatchlistGroupSelection`) |

The composition reuses `get_market_data_view()` internally — derive symbols from watchlist, then call the existing method.

## Symbol source rules

- Symbols are derived from the **current in-memory watchlist snapshot** (`inner.watchlist_snapshot.items`).
- No OpenD call is made to refresh the watchlist.
- The watchlist snapshot is populated at startup and updated by explicit `RefreshWatchlist`.
- If the client wants fresh symbols, it calls `RefreshWatchlist` first.

## Watchlist group selection rules

- `group_name: None` → use all items from current watchlist snapshot.
- `group_name: Some(name)` → filter items whose `group_names` contain the specified name.
- If the named group does not exist, return empty results (not an error), plus diagnostics indicating the group was not found.

## Dedup rules using full `Security`

- Watchlist snapshot items use `WatchlistItem.security` which is a full `Security` (market + code + security_type).
- Dedup preserves full `Security` identity — `US.AAPL` and `HK.AAPL` are separate.
- The existing dedup is inherited from the watchlist snapshot construction.

## Output model

The response reuses `MarketDataView` for per-symbol data, plus a top-level diagnostics block:

```rust
WatchlistMarketDataView {
    request_id,
    view: MarketDataView { results: Vec<MarketDataViewEntry> },
    symbol_count: usize,
    diagnostics: WatchlistMarketDataViewDiagnostics {
        watchlist_source: WatchlistSnapshotSource,
        total_candidates: usize,
    },
}
```

`WatchlistSnapshotSource` (or reuse `WatchlistSource` if applicable) indicates whether the watchlist came from a live OpenD query or cached in-memory snapshot.

## Partial failure model

Same as `GetMarketDataView`:
- Per-symbol errors in `MarketDataViewEntry.errors`
- Per-period errors scoped by `MarketDataViewErrorScope`
- One symbol/period failure does not affect others
- Empty watchlist returns `symbol_count: 0` with empty `results`

## Cache/staleness behavior

- Watchlist snapshot: Uses current in-memory cache. Staleness depends on last `RefreshWatchlist` call.
- Basic quotes: Cache-first with OpenD fallback (same as `GetMarketDataView`).
- K-line candles: Cache-first with OpenD fetch on miss (same as `GetMarketDataView`).
- No new cache layer is added.

## No-subscription-mutation rule

Same as `GetMarketDataView` — the command is read-only. It must not:
- Call `EnsureSymbolFeeds`
- Call `SubscribeEvents`
- Call `refresh_watchlist_runtime`
- Call `startup_feed_acquisition`
- Mutate `restored_subscriptions`
- Mutate `feed_owners`
- Mutate `last_refresh`

## Design decisions

### 1. Should the first watchlist view read current daemon cache or refresh OpenD?

**Read current daemon watchlist snapshot only.** No implicit OpenD refresh. Rationale:
- The command is a query/view, not a mutation.
- If the client wants fresh symbols, it calls `RefreshWatchlist` explicitly.
- This avoids unexpected latency or side effects from implicit OpenD calls.
- Consistent with the read-only philosophy of `GetMarketDataView`.

### 2. What inputs should the command accept?

**Option C: `{ group_name: Option<String>, periods: Vec<KlinePeriod> }`**
- `None` = all watchlist symbols.
- `Some(name)` = filter by group name.

### 3. Should it support all groups or named group first?

**Both** via `Option<String>`. All groups by default (`None`), optional named group filter. Smallest useful scope while supporting both use cases.

### 4. Should the command reuse `GetMarketDataView` internally?

**Yes.** The service method derives symbols from the watchlist snapshot, then delegates to `get_market_data_view()`.

### 5. Should it mutate subscription state?

**No.** Read-only, same as `GetMarketDataView`.

### 6. How should empty watchlist be represented?

**Success with `symbol_count: 0` and empty `results`.** Plus diagnostics indicating empty watchlist.

### 7. How should source diagnostics be exposed?

Via `WatchlistMarketDataViewDiagnostics`:
- `watchlist_source`: The origin of the watchlist snapshot (from config/bootstrap mode)
- `total_candidates`: Number of symbols found

Per-symbol diagnostics are inherited from `MarketDataViewEntry.snapshot_source` and `MarketDataViewEntry.errors`.

### 8. How should partial failures be handled?

Same as `GetMarketDataView` — structured per-symbol/per-period errors. No all-or-nothing failure.

### 9. What tests are required?

14 tests proposed (see "Tests/guards to add" below).

### 10. What should the next implementation phase be called?

**Phase 181: Watchlist market data view implementation**

Report path: `reports/phase-181-watchlist-market-data-view-report.md`

## Tests/guards to add

At minimum:

1. Derived symbols match current watchlist snapshot items.
2. Empty watchlist returns success-empty result.
3. Named group filter works.
4. Unknown group name returns empty result, not error.
5. Full `Security` identity — US.AAPL and HK.AAPL as separate entries.
6. Partial snapshot failure produces structured error per symbol.
7. Partial candle failure produces structured error per period.
8. No subscription count mutation.
9. No subscriber count mutation.
10. No feed ownership mutation.
11. No last_refresh mutation.
12. Does not call RefreshWatchlist (architecture guard).
13. Serde roundtrip for IPC request.
14. Serde roundtrip for IPC response.

## Rollback/fallback considerations

- The feature is purely additive — new IPC command, existing commands unchanged.
- No config flag needed.
- Can be disabled by removing the IPC handler.

## Explicit non-goals

1. No GUI/TUI/web UI.
2. No local technical indicator calculation.
3. No polling/retry loop.
4. No strategy/backtest engine.
5. No order placement.
6. No account/trade API.
7. No OpenD protocol guess.
8. No subscription mutation as a side effect.
9. No implicit `RefreshWatchlist` call.
10. No new caching layer.
11. No replacement of existing IPC commands.
12. No code-only symbol dedup.
