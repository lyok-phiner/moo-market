# Market Data View Baseline

## Purpose

This document records the accepted behavior of the market data view commands (`GetMarketDataView` and `GetWatchlistMarketDataView`) at the Phase 183 closure.

## Explicit-symbol view: `GetMarketDataView`

### Request

```rust
IpcRequest::GetMarketDataView {
    symbols: Vec<Security>,
    periods: Vec<KlinePeriod>,
}
```

### Response

```rust
IpcResponse::MarketDataViewResult {
    view: MarketDataView {
        results: Vec<MarketDataViewEntry>,
    },
}

MarketDataViewEntry {
    security: Security,
    snapshot: Option<BasicQuote>,
    snapshot_source: Option<GetSnapshotSource>,
    candles: Vec<CandlesView>,
    errors: Vec<MarketDataViewError>,
}
```

### Behavior

- Determines market state explicitly for diagnostics and source policy context.
- Returns per-symbol basic quote from existing live/subscribed BasicQuote cache/OpenD path via `Qot_GetBasicQot = 3004` when already available/subscribed.
- If BasicQuote is unavailable, empty, or subscription-required, fetches latest read-only market snapshot via `Qot_GetSecuritySnapshot = 3203` / `get_market_snapshot`.
- Returns per-symbol/per-period K-line candles via `Qot_RequestHistoryKL = 3103` only for explicitly requested candle periods.
- Supported periods: 3m, 15m, 1h (and all existing `KlinePeriod` variants).
- Snapshot source diagnostics: `Cache` or `OpenD` from existing snapshot path.
- Latest quote source policy: usable BasicQuote when already available/subscribed → usable Market Snapshot → explicit no-data/error diagnostic.
- Hidden quote fallback is prohibited: daily/history K-line data must not be used to populate latest quote fields when BasicQuote/Snapshot is unavailable or unusable.
- Closed/unknown-market behavior: usable market snapshot remains the latest quote source; if snapshot is unavailable/unusable, the entry returns explicit diagnostics and no historical quote substitution.
- Partial failure: per-symbol/per-period structured errors via `MarketDataViewError`.
- Read-only: does not subscribe, does not call `EnsureSymbolFeeds`, does not refresh.
- No subscription/ownership/refresh state mutation.

## Watchlist-derived view: `GetWatchlistMarketDataView`

### Request

```rust
IpcRequest::GetWatchlistMarketDataView {
    group_name: Option<String>,
    periods: Vec<KlinePeriod>,
}
```

### Response

```rust
IpcResponse::WatchlistMarketDataViewResult {
    view: WatchlistMarketDataView {
        view: MarketDataView,
        symbol_count: usize,
        diagnostics: WatchlistMarketDataViewDiagnostics,
    },
}

WatchlistMarketDataViewDiagnostics {
    watchlist_source: WatchlistMarketDataViewSource,
    group_name: Option<String>,
    group_found: bool,
    total_candidates: usize,
    deduped_symbols: usize,
}
```

### Behavior

- Reads current daemon watchlist/custom group in-memory snapshot only. No OpenD refresh.
- `group_name: None` returns all daemon-known watchlist symbols.
- `group_name: Some(name)` filters by group name.
- Missing group returns success-empty with `group_found: false`.
- Delegates to `GetMarketDataView` for per-symbol data.
- Diagnostics state: source always `CurrentDaemonWatchlistSnapshot`.
- Same read-only/no-mutation guarantees as `GetMarketDataView`.

## Supported periods

All existing `KlinePeriod` variants are supported. The following periods have been verified at runtime:

- `Min3` (3m)
- `Min15` (15m)
- `Min60` (1h)

## Source diagnostics

| Field | Source |
|---|---|
| `snapshot_source` | Cache / OpenD from existing `GetSnapshot` / BasicQuote path |
| `quote_source` | `BasicQuote` when quote display came from live/subscribed BasicQuote; `MarketSnapshot` when it came from `Qot_GetSecuritySnapshot = 3203` |
| `quote_time` | BasicQuote update time/timestamp or market snapshot `update_time`; clients must surface this for snapshot latest quote visibility |
| `market_snapshot` | Normalized daemon API model for latest market snapshot fields (`last_price`, `prev_close_price`, `open/high/low`, `volume`, `turnover`, `update_time`) |
| `fallback_source` | Deprecated/legacy field retained for API compatibility; Phase 211 production latest quote path must leave it absent unless a future explicit history view is approved |
| `fallback_time` | Deprecated/legacy field retained for API compatibility; normal latest quote rows must not populate it |
| `fallback_reason` | Deprecated/legacy field retained for API compatibility; hidden `fallback=previous_trading_day` latest quote substitution is prohibited |
| `candle status` | `FeedDataStatus` from existing `CandlesView` path |
| `watchlist_source` | Always `CurrentDaemonWatchlistSnapshot` |

## Official market data flow and latest quote source

Phase 211 defines the canonical flow in `docs/official_market_data_flow.md`.

Official API facts used:

- `get_market_state` / `Qot_GetMarketState = 3223` provides market-state diagnostics; current code maps pre-market, regular, after-hours, closed, auction, unknown, and unavailable states.
- `get_stock_quote` / `Qot_GetBasicQot = 3004` requires prior Basic quote subscription for real-time subscribed quotes, so it is not sufficient as the only source for read-only market-data view.
- `get_market_snapshot` / `Qot_GetSecuritySnapshot = 3203` accepts a security list and returns latest snapshot fields such as `updateTime`, `curPrice`, `lastClosePrice`, `openPrice`, `highPrice`, `lowPrice`, `volume`, `turnover`, plus proto fields for pre-market/after-hours/overnight data.
- `request_history_kline` / `Qot_RequestHistoryKL = 3103` is the explicit historical/candle API, not a hidden latest quote fallback.

Latest quote-display rules:

1. Query market state for diagnostics/source context.
2. Use BasicQuote only when the existing subscribed/cache path returns a usable latest quote.
3. If BasicQuote is absent, empty, unusable, or subscription-required, use `Qot_GetSecuritySnapshot = 3203` as the primary read-only latest quote source.
4. Snapshot is usable only when `last_price` is finite and greater than zero.
5. `last` = snapshot `last_price`.
6. If `prev_close_price` is finite and greater than zero, daemon computes `change = last_price - prev_close_price` and `change_rate = change / prev_close_price * 100`.
7. If `prev_close_price` is missing or zero, daemon displays last only and leaves change/change% absent.
8. `quote_time` is populated from snapshot `update_time` when available.
9. If latest quote cannot be obtained, return explicit diagnostics such as `basic_quote_empty_or_subscription_required`, `snapshot_quote_failed: ...`, `snapshot_quote_empty`, `snapshot_quote_unusable`, and `latest_quote_unavailable: ... no history quote substitution performed`.
10. Do not query daily history to fill `quote_display`, `quote_source`, `quote_time`, `fallback_source`, `fallback_time`, or `fallback_reason` for latest quote rows.

## Hidden market-data fallback prohibition

The previous Phase 208/209 hidden previous-trading-day quote fallback is removed from production latest quote paths. Prohibited behavior:

- BasicQuote empty → daily history quote.
- Snapshot failed/empty/unusable → daily history quote.
- Unknown market state → daily history quote shown as latest.
- TUI Source column showing `PrevDay` for normal latest quote rows.

Historical K-line remains available only for explicit candle/history requests through `Qot_RequestHistoryKL = 3103`.

If an operator wants previous trading day data, it must be surfaced as an explicit history/candle result or a future explicit history view, not hidden latest quote substitution.

## Read-only guarantees

Both commands:
- Do not call `EnsureSymbolFeeds`
- Do not call `SubscribeEvents`
- Do not call `refresh_watchlist_runtime`
- Do not call `startup_feed_acquisition`
- Do not mutate subscription table
- Do not mutate feed ownership
- Do not mutate restored subscriptions
- Do not mutate `last_refresh`
- Do not trigger OpenD watchlist refresh
- Do not subscribe or unsubscribe

## Partial failure semantics

| Scenario | Behavior |
|---|---|
| Snapshot fails, candles succeed | Error in `errors` list, candles returned normally. |
| Candle period fails, others succeed | Error for that period, other periods returned. |
| One symbol fails, others succeed | Error for that symbol, other symbols returned. |
| Empty watchlist (watchlist view) | Success-empty with `symbol_count: 0`. |
| Missing group (watchlist view) | Success-empty with `group_found: false`. |
| Unknown/unsupported period | Error in per-symbol errors. |

## OpenD protocol evidence

- `Qot_GetBasicQot = 3004` — subscribed BasicQuote path, confirmed in `src/opend/get_basic_quote.rs`; official API requires prior subscription for real-time quote data.
- `Qot_GetSecuritySnapshot = 3203` — latest market snapshot quote path, confirmed in `src/opend/get_security_snapshot.rs` and `proto/Qot_GetSecuritySnapshot.proto`.
- `Qot_RequestHistoryKL = 3103` — explicit historical K-line/candle path, confirmed in `src/opend/request_history_kline.rs`; it must not be used as hidden latest quote fallback.
- `Qot_GetKL = 3006` remains subscription-required/non-primary for historical fetch-on-miss and is not used by daemon fetch-on-miss or hidden fallback.

## Full `Security` identity

All symbol dedup and ownership uses full `Security` (market + code + security_type). `US.AAPL` and `HK.AAPL` are distinct.
