# Official Market Data Flow

## Purpose

This document defines the accepted market-data flow after Phase 211.

The governing rule is:

> If the selected official latest-data API does not return usable latest data, surface an explicit diagnostic. Do not silently substitute historical data as a latest quote.

## Official/proto evidence

Repository proto/source evidence used by the implementation:

| Capability | Official OpenD API | Protocol ID | Project evidence | Notes |
|---|---:|---:|---|---|
| Market state | `get_market_state` / `Qot_GetMarketState` | `3223` | `src/opend/market_state.rs`, `proto/Qot_GetMarketState.proto`, `proto/Qot_Common.proto` | Does not require a project subscription path. Used for diagnostics/source selection, not for fabricating data. |
| Latest market snapshot | `get_market_snapshot` / `Qot_GetSecuritySnapshot` | `3203` | `src/opend/get_security_snapshot.rs`, `proto/Qot_GetSecuritySnapshot.proto` | Primary read-only latest quote source for market-data view. |
| Subscribed real-time quote | `get_stock_quote` / `Qot_GetBasicQot` | `3004` | `src/opend/get_basic_quote.rs`, `proto/Qot_GetBasicQot.proto` | Requires prior Basic quote subscription; current project exposes explicit subscription ownership outside TUI. |
| Historical K-line | `request_history_kline` / `Qot_RequestHistoryKL` | `3103` | `src/opend/request_history_kline.rs`, `proto/Qot_RequestHistoryKL.proto` | Explicit historical/candle data only. Not a latest quote fallback. |
| Subscribed real-time K-line | `Qot_GetKL` | `3006` | `src/opend/get_kline.rs` | Legacy/non-primary for daemon fetch-on-miss and remains prohibited for hidden fallback. |

## Market-state mapping

Current code maps `Qot_Common.QotMarketState` as follows:

| Normalized state | Raw OpenD values currently mapped |
|---|---|
| `PreMarket` | `PreMarketBegin`, `PreMarketEnd` |
| `Regular` | `Morning`, `Afternoon`, `Night`, `FutureOpen` |
| `AfterHours` | `AfterHoursBegin`, `AfterHoursEnd`, `StibAfterHoursBegin`, `StibAfterHoursEnd` |
| `Closed` | `Closed`, `None`, `AfternoonEnd`, `FutureClose` |
| `Auction` | `Auction`, `HkCas`, `CloseAuction` |
| `Unknown(raw)` | all unmapped raw values |
| `Unavailable` | internal unavailable state |

US extended-hours states are represented distinctly when OpenD returns pre-market or after-hours raw states, because the normalized model has `PreMarket` and `AfterHours`.

Market state guides diagnostics and future source policy. It does not guarantee data availability. The selected official data API response remains authoritative for whether latest quote data exists.

## Layering

```text
L1 OpenD protocol wrappers
L2 MooClient API wrappers
L3 Daemon market-data service / policy
L4 IPC API responses
L5 TUI display-only rendering
```

### L1 OpenD protocol wrappers

- Own protocol IDs and proto field projection.
- Do not perform daemon policy decisions.
- Do not fabricate values.
- Examples: `get_security_snapshot`, `get_basic_quote`, `get_market_state`, `request_history_kline`.

### L2 MooClient API wrappers

- Expose typed methods around L1.
- Preserve explicit errors.
- Do not hide OpenD failures as successful market data.

### L3 Daemon market-data service / policy

- Determines market state for diagnostics.
- Uses official latest quote policy.
- Builds explicit per-symbol errors.
- Keeps historical K-line as candle/history data only.
- Does not mutate subscriptions, watchlists, or refresh state for read-only market-data view.

### L4 IPC API responses

- Serialize source, update time, normalized snapshot fields, candle data, and per-scope errors.
- Preserve explicit no-data and subscription-required diagnostics.

### L5 TUI display-only rendering

- Displays backend-provided fields and diagnostics.
- Does not call OpenD.
- Does not subscribe, refresh, or ensure feeds automatically.
- Does not compute prices, changes, percentages, rankings, indicators, or fallback dates.

## Latest quote policy

For `GetMarketDataView` and `GetWatchlistMarketDataView` latest quote display:

1. Query market state for diagnostics/source context.
2. Read BasicQuote through the existing snapshot path. If usable and already available/subscribed, display it with `quote_source=BasicQuote`.
3. If BasicQuote is empty/unusable/subscription-required, try `Qot_GetSecuritySnapshot = 3203` as the primary read-only latest quote source.
4. If market snapshot returns usable latest quote data, display it with `quote_source=MarketSnapshot` and `quote_time=<updateTime>`.
5. If market snapshot fails, is empty, or is unusable, return explicit diagnostics such as:
   - `snapshot_quote_failed: ...`
   - `snapshot_quote_empty`
   - `snapshot_quote_unusable`
   - `latest_quote_unavailable: source=MarketSnapshot market_state=<state> market_state_source=<source>; no history quote substitution performed`
6. Do not query daily history to fill latest quote fields.
7. Do not set `fallback_source=PreviousTradingDayHistory` for latest quote view.

## Market snapshot fields

The normalized snapshot model projects official snapshot fields:

- `updateTime` → `update_time` / `quote_time`
- `curPrice` → `last_price`
- `openPrice` → `open_price`
- `highPrice` → `high_price`
- `lowPrice` → `low_price`
- `lastClosePrice` → `prev_close_price`
- `volume` / `hpVolume` → `volume`
- `turnover` → `turnover`

The proto also contains `preMarket`, `afterMarket`, and `overnight` `PreAfterMarketData` fields. Phase 211 documents their existence but does not project them into the public API yet.

Snapshot usability for latest quote display currently requires finite `last_price > 0`.

## BasicQuote subscription limitation

`Qot_GetBasicQot = 3004` is a subscribed real-time quote API. Current wrapper maps the official subscription-required OpenD error into an empty quote result so callers can proceed to `Qot_GetSecuritySnapshot`.

If an operator-requested live subscription mode is added later, it must be explicit and daemon-owned:

- explicit operator request only
- subscription ownership/refcount through existing daemon feed lease tables
- cleanup through existing delayed unsubscribe policy
- no TUI direct OpenD
- no accidental background subscription
- no hidden market-data substitution

Phase 211 does not implement a new subscribed live mode.

## Historical K-line policy

`Qot_RequestHistoryKL = 3103` remains valid for explicit historical/candle requests:

- `GetCandlesView`
- candle columns requested by `GetMarketDataView`
- explicit future history views

It must not be used as hidden latest quote fallback.

For non-market hours, if an operator wants the previous trading day close or historical daily bars, that must be represented as an explicit history/candle request or future explicit history view, not as latest quote substitution.

## Error/diagnostic model

The implementation uses `MarketDataViewError` entries rather than hiding source failures.

Conceptual availability states:

```rust
MarketDataAvailability {
    Available,
    SnapshotUnavailable,
    SnapshotEmpty,
    SnapshotUnusable,
    SubscriptionRequired,
    MarketStateUnavailable,
    HistoryQuotaExceeded,
    HistoryUnavailable,
}
```

Current serialized API uses strings in `MarketDataViewError.message`; future phases may replace or supplement these with a typed enum. The required behavior is already in force: explicit errors are visible to IPC/TUI and historical data is not silently substituted as latest quote.

## Hidden market-data fallback prohibition

The following are prohibited in production latest quote paths:

- BasicQuote empty → history quote value.
- Snapshot failure/empty/unusable → previous-day quote value.
- Unknown market state → previous-day quote value shown as latest quote.
- Daily K-line close displayed as `Last` unless the request is explicitly a historical/candle view.
- TUI `PrevDay` source label for normal latest quote rows.

## Read-only guarantees

Market-data views must not automatically call:

- `RefreshWatchlist`
- `EnsureSymbolFeeds`
- `SubscribeEvents`
- OpenD subscribe/unsubscribe
- startup feed acquisition
- watchlist modification

TUI remains:

```text
moo-daemon <-- IPC --> moo-tui
```
