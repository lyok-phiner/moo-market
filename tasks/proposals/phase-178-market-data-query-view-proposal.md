# Phase 178: Market Data Query View — Architecture Proposal

## Problem statement

The daemon currently provides separate IPC commands for snapshots (`GetSnapshot`), K-line (`GetCandlesView`), watchlist (`GetWatchlistView`), and status (`GetStatus`). A client building a real-time watchlist screen must call multiple IPC commands and compose the results manually. This is inefficient and requires the client to understand the internal data model.

A single aggregate `GetMarketDataView` command would reduce client complexity and provide a unified view of per-symbol market data.

## Current baseline behavior

1. `GetSnapshot(securities, sub_types)` — returns cached or OpenD-fetched basic quotes.
2. `GetCandlesView(symbol, period, limit)` — returns cached or OpenD-fetched K-line data.
3. `GetWatchlistView` — returns watchlist/custom group symbol list.
4. `GetStatus` — returns daemon diagnostics and startup/refresh history.
5. `RefreshWatchlist` — returns gating decisions and diff.
6. No command composes multiple data sources.
7. No command mutates subscription state on read.

## Proposed user-facing daemon capability

A new IPC command `GetMarketDataView` that returns:

- per-symbol snapshot (basic quote)
- per-symbol K-line candles for requested periods (3m, 15m, 1h)
- per-symbol source diagnostics (cache vs OpenD)
- watchlist group membership context

The command is read-only. It does not subscribe, unsubscribe, refresh watchlist, or calculate indicators.

## IPC/API shape options

### Option A: Explicit symbols + periods

```rust
IpcRequest::GetMarketDataView {
    request_id: Option<u64>,
    symbols: Vec<Security>,
    periods: Vec<KlinePeriod>,
}
```

Response:

```rust
IpcResponse::MarketDataView {
    request_id: Option<u64>,
    results: Vec<MarketDataViewEntry>,
}

pub struct MarketDataViewEntry {
    pub security: Security,
    pub snapshot: Option<BasicQuote>,
    pub snapshot_source: GetSnapshotSource,
    pub candles: Vec<CandlesView>,
    pub errors: Vec<String>,
}
```

### Option B: Watchlist-derived symbols

```rust
IpcRequest::GetWatchlistMarketDataView {
    request_id: Option<u64>,
    periods: Vec<KlinePeriod>,
    group_name: Option<String>,  // None = all watchlist
}
```

### Option C: Dashboard (combined)

Combines watchlist + snapshots + candles + diagnostics in a single response.

### Recommended: Option A (explicit symbols)

**Rationale**:
- Reuses existing IPC patterns (symbols as `Vec<Security>`).
- Does not couple the view to watchlist state.
- Client can request any symbols it has interest in.
- Works for watchlist and non-watchlist symbols equally.
- Composability: client can combine with `GetWatchlistView` if needed.

## Recommended IPC/API shape

```rust
pub enum IpcRequest {
    // ... existing variants ...
    GetMarketDataView {
        request_id: Option<u64>,
        symbols: Vec<Security>,
        periods: Vec<KlinePeriod>,
    },
}

pub enum IpcResponse {
    // ... existing variants ...
    MarketDataView {
        request_id: Option<u64>,
        results: Vec<MarketDataViewEntry>,
    },
}

pub struct MarketDataViewEntry {
    pub security: Security,
    pub snapshot: Option<BasicQuote>,
    pub snapshot_source: GetSnapshotSource,
    pub candles: Vec<CandlesView>,
    pub errors: Vec<String>,
}
```

## Affected files/modules

| File | Change |
|---|---|
| `src/ipc/message.rs` | Add `GetMarketDataView` request + response variants, add `MarketDataViewEntry` struct (or keep in api/types). |
| `src/ipc/handlers.rs` | Add handler for `GetMarketDataView` that calls service method. |
| `src/daemon/service.rs` | Add `get_market_data_view()` method that composes snapshot + candles per symbol. |
| `src/api/types.rs` | Add `MarketDataViewEntry` struct if not in message.rs. |
| `src/daemon/mod.rs` | Export new types if needed. |
| `src/client.rs` | Add client helper if desired. |
| `tests/daemon_tests.rs` | Add service-level tests. |
| `tests/ipc_tests.rs` | Add serde roundtrip tests. |
| `examples/` | Add or update probe. |

## Existing data sources to compose

| Data | Source | Method |
|---|---|---|
| Basic quote (snapshot) | `GetSnapshot` path | `get_snapshot()` via `DaemonQuoteClient` |
| K-line candles | `GetCandlesView` path | `get_candles_view()` via cache/OpenD fallback |
| Watchlist context | Not included in Option A | Client can call separately |

The composition happens inside the service method, reusing existing internal methods that don't require IPC roundtrips.

## OpenD/source evidence

- **Snapshot/basic quote**: Uses `Qot_GetBasicQot = 3004` via `src/opend/get_basic_qote.rs` (confirmed protocol ID).
- **K-line history**: Uses `Qot_RequestHistoryKL = 3103` via `src/opend/request_history_kline.rs` (confirmed since Phase 144).
- **Existing IPC requests**: `GetSnapshot`, `GetCandlesView`, `GetStatus` (all confirmed in `src/ipc/message.rs`).
- **Existing result types**: `BasicQuote`, `CandlesView`, `CandleView`, `GetSnapshotResult`, `GetSnapshotSource` (all confirmed in `src/api/types.rs`).

## Symbol input model

**Explicit `Vec<Security>`** — the client provides the symbols. This is the simplest and most composable input model. Clients can:
- Pass watchlist symbols obtained from `GetWatchlistView`
- Pass user-typed symbols
- Pass symbols from any other source

## Output model

Per-symbol:

- `security`: The requested symbol
- `snapshot: Option<BasicQuote>`: Latest basic quote (None if unavailable)
- `snapshot_source: GetSnapshotSource`: Whether snapshot is from cache or fresh OpenD fetch
- `candles: Vec<CandlesView>`: One `CandlesView` per requested period
- `errors: Vec<String>`: Per-symbol errors (empty on full success)

## Period support

Requested via `Vec<KlinePeriod>` — client chooses periods. Supported periods are the same as `GetCandlesView`: `Min3`, `Min5`, `Min15`, `Min30`, `Min60`, `Day`, `Week`, `Month` (matching existing `KlinePeriod` enum).

## Cache/fallback behavior

- **Snapshot**: Cache-first (same as `GetSnapshot`). Returns cached quote if available; fetches from OpenD on cache miss.
- **Candles**: Cache-first (same as `GetCandlesView`). Returns cached bars if available; fetches from `Qot_RequestHistoryKL = 3103` on cache miss.

No new caching layer is added.

## Error and partial-result semantics

| Scenario | Behavior |
|---|---|
| Snapshot succeeds, candles fail | `entry.errors` contains candle error. Snapshot is still returned. |
| Candles succeed, snapshot fails | `entry.snapshot` is None. Candle data is still returned. |
| One symbol fails completely | That entry has errors. Other symbols are unaffected. |
| One period fails, others succeed | That period's `CandlesView` has error status. Others are returned. |
| OpenD returns empty K-line | `CandlesView` with `status: FeedDataStatus::Ok`, empty `items`. |
| Market is closed | K-line returns historical data. Snapshot may return last available quote. |

**No all-or-nothing failure**: Partial results are returned whenever possible.

## No local calculation rule

The command returns raw data as received from OpenD or cache. No indicators (MA, EMA, RSI, MACD, etc.) are calculated. No prices are invented.

## Runtime verification plan for implementation phase

1. Normal daemon session.
2. Call `GetMarketDataView` with US.AAPL, US.NVDA, periods=3m,15m,1h.
3. Verify per-symbol results contain snapshot + candles.
4. Verify snapshot_source reflects cache/OpenD.
5. Verify candle counts match expected.
6. Verify unknown symbol returns error entry.
7. Call `GetStatus` to confirm no subscription state mutation.
8. K-line verification: AAPL/NVDA 3m/15m/1h still work via existing `GetCandlesView`.
9. Diagnostic force-fail session to verify error handling.

## Tests/guards to add

At minimum:

- `get_market_data_view_returns_snapshot_and_candles`: Verify both data sources are composed.
- `get_market_data_view_partial_failure`: One fails → others still return.
- `get_market_data_view_unknown_symbol`: Error entry for unknown symbol.
- `get_market_data_view_does_not_subscribe`: Check subscription state unchanged.
- `get_market_data_view_full_security_identity`: US.AAPL and HK.AAPL separate.
- `MarketDataViewEntry` serde roundtrip.
- No legacy unconditional subscribe path guard.

## Rollback/fallback considerations

- The feature is purely additive (new IPC command). Existing commands are unchanged.
- No config flag needed — if not called, no impact.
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
9. No replacement of existing IPC commands.
10. No new caching layer.

## Design decisions

### 1. What is the first useful market-data view?

**Option A: `GetMarketDataView(symbols, periods)`** — explicit symbols + periods.

This is the most composable and testable option. Clients can request exactly the symbols and periods they need.

### 2. Should it compose existing IPC calls or add a new aggregate IPC?

**New aggregate IPC** that internally calls existing service methods without IPC roundtrips. This avoids the overhead of multiple IPC messages while reusing proven internal logic.

### 3. Should symbols be explicit or watchlist-derived?

**Explicit `Vec<Security>`**. The client provides the symbols. Watchlist-derived is a future enhancement.

### 4. What should happen on partial failures?

**Structured partial results** — per-symbol errors lists, per-period error status in `CandlesView`. No all-or-nothing failure.

### 5. Should this subscribe feeds?

**No.** The command is read-only and does not subscribe/unsubscribe.

### 6. Should it calculate indicators?

**No.** Raw quotes and candles only.

### 7. How should source diagnostics be exposed?

Through `snapshot_source: GetSnapshotSource` (Cache/OpenD) and per-symbol `errors: Vec<String>`.

### 8. What tests are required?

12 tests proposed (see "Tests/guards to add" above).

### 9. What should the next implementation phase be called?

**Phase 178: Market data query view implementation**

Report path: `reports/phase-178-market-data-query-view-report.md`
