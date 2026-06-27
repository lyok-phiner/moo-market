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

- Returns per-symbol basic quote from existing live/subscribed BasicQuote cache/OpenD path via `Qot_GetBasicQot = 3004` when available.
- If BasicQuote is unavailable or unusable, fetches latest read-only market snapshot via `Qot_GetSecuritySnapshot = 3203` / `get_market_snapshot`.
- Returns per-symbol/per-period K-line candles via `Qot_RequestHistoryKL = 3103`.
- Supported periods: 3m, 15m, 1h (and all existing `KlinePeriod` variants).
- Snapshot source diagnostics: `Cache` or `OpenD` from existing snapshot path.
- Quote source priority: usable BasicQuote → usable Market Snapshot → closed/unknown-market previous completed trading day daily history fallback → explicit no-data diagnostic.
- Closed-market behavior: usable market snapshot is preferred before historical daily fallback because it is the direct latest snapshot quote source and carries `update_time`.
- Closed-market fallback: when market state is not open and BasicQuote/market snapshot/candle data has no usable quote/candles, the daemon may fetch daily history via `Qot_RequestHistoryKL = 3103` and expose previous completed trading day quote-display fields.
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
| `fallback_source` | `PreviousTradingDayHistory` when closed/unknown-market fallback populates quote display from daily history |
| `fallback_time` | Exact selected daily K-line bar time/date used for fallback, copied from `CandleView.time` |
| `fallback_reason` | Structured diagnostic string such as `fallback=previous_trading_day fallback_reason=market_closed_snapshot_empty selected_bar=2026-06-26 16:00:00` |
| `candle status` | `FeedDataStatus` from existing `CandlesView` path |
| `watchlist_source` | Always `CurrentDaemonWatchlistSnapshot` |

## Market snapshot latest quote source

Phase 210 integrates `Qot_GetSecuritySnapshot = 3203` as the preferred read-only latest quote source after BasicQuote and before historical daily fallback.

Official API facts used:

- `get_stock_quote` / `Qot_GetBasicQot = 3004` requires prior subscription for real-time subscribed quotes, so it is not sufficient as the only source for read-only market-data view.
- `get_market_snapshot` / `Qot_GetSecuritySnapshot = 3203` accepts a security list and returns latest snapshot fields such as `updateTime`, `curPrice`, `lastClosePrice`, `openPrice`, `highPrice`, `lowPrice`, `volume`, and `turnover`.
- `request_history_kline` / `Qot_RequestHistoryKL = 3103` remains the historical fallback source.

Snapshot quote-display rules:

1. Snapshot is usable only when `last_price` is finite and greater than zero.
2. `last` = `last_price`.
3. If `prev_close_price` is finite and greater than zero, daemon computes `change = last_price - prev_close_price` and `change_rate = change / prev_close_price * 100`.
4. If `prev_close_price` is missing or zero, daemon displays last only and leaves change/change% absent.
5. `quote_time` is populated from snapshot `update_time` when available.
6. `fallback_source` remains `None` for market snapshot because snapshot is latest quote data, not historical fallback.
7. If the snapshot request fails or is empty/unusable, the entry carries explicit diagnostics such as `snapshot_quote_failed: ...`, `snapshot_quote_empty`, or `snapshot_quote_unusable`, and closed/unknown-market daily fallback may still run.

## Closed-market previous trading day fallback

When market state is `Closed`, `AfterHours`, `Halted`, or otherwise mapped to not-open, and BasicQuote/market snapshot/candle data has no usable quote/candle data for a symbol, the daemon attempts a read-only daily historical fallback:

1. Fetch daily K-line history through existing `Qot_RequestHistoryKL = 3103` cache/fetch path.
2. Parse the daily bar date from `CandleView.time` using the documented/project-observed `YYYY-MM-DD` prefix (for example `2026-06-26` or `2026-06-26 16:00:00`).
3. Determine the latest eligible completed US daily bar date from current Eastern Time:
   - Saturday/Sunday selects the prior Friday.
   - Weekday pre-open selects the prior market weekday.
   - Weekday post-close may select today's completed bar.
4. Exclude bars after the latest eligible completed date and select the latest remaining bar deterministically, sorting returned bars by parsed date first.
5. Expose the selected bar's exact `CandleView.time` as `fallback_time`.
6. Include the selected bar date/time in `fallback_reason` as `selected_bar=...` and include `latest_allowed_bar=...`.
7. Set `MarketDataQuoteDisplay.last` to the selected bar close.
8. If a previous eligible daily bar exists, compute `change` and `change_rate` daemon-side from previous close to selected close.
9. If only one eligible daily bar is available, expose last/close only and leave `change`/`change_rate` absent.
10. Set `fallback_source = PreviousTradingDayHistory`.
11. If no daily history is available, return explicit diagnostic `previous trading day fallback: no daily history data`.
12. If a daily bar time cannot be parsed/validated, do not silently present it as confirmed previous-trading-day data; return an explicit `fallback_date_unverified` diagnostic and leave fallback quote display absent.

Unknown market state currently attempts the same read-only fallback and includes `market_state_unknown_snapshot_empty` in `fallback_reason`; when fallback succeeds, it still includes `fallback_time` and `selected_bar=...`.

Date correctness limitation: there is no independent exchange holiday calendar in this phase. The daemon relies on OpenD's returned historical daily bars plus weekend/pre-open/post-close gating to avoid using an arbitrary latest returned bar or an unfinished current-day bar.

Intraday previous-session fallback for 3m/15m/1h is intentionally not implemented in this phase. When fallback is attempted and intraday periods remain empty, the diagnostic is explicit:

```text
closed market: intraday previous-session fallback not implemented
```

The daemon must not leave misleading `NotRequested` diagnostics for fallback paths it attempted or intentionally limited.

Fallback source alone is insufficient for operator trust; clients must surface `fallback_time` or the selected-bar diagnostic so the operator can see which trading date is displayed.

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
- `Qot_RequestHistoryKL = 3103` — historical K-line path and previous-trading-day fallback path, confirmed in `src/opend/request_history_kline.rs`.
- `Qot_GetKL = 3110` remains legacy/non-primary and is not used by market-data-view fallback.

## Full `Security` identity

All symbol dedup and ownership uses full `Security` (market + code + security_type). `US.AAPL` and `HK.AAPL` are distinct.
