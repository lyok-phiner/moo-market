# Relative Strength Heatmap — Authoritative Technical Design

## 1. Status

This document is the authoritative design for the TUI relative-strength heatmap.

K_1M is the authoritative time-series source. Sub + GetKL + UpdateKL is the future integration path.
BasicQuote sampling is rejected.

## 2. User-visible objective

Append a compact one-minute relative-strength heat strip at the right end of each Watchlist symbol row.

## 3. Official moomoo data sources

### 3.1 K_1M is the v1 source

Moomoo supports real-time one-minute candlestick subscription (`SubType::K_1M`). Official references:

- https://openapi.moomoo.com/moomoo-api-doc/en/quote/get-kl.html
- https://openapi.moomoo.com/moomoo-api-doc/en/quote/update-kl.html
- https://openapi.moomoo.com/moomoo-api-doc/en/quote/quote.html

The engine does not import OpenD/protobuf types. It consumes project-owned `MinuteCandle`.

### 3.2 Market state

Moomoo `GetGlobalState` returns `marketUS`. U.S. regular trading state is `AFTERNOON`. The engine targets RTH only.

## 4. Indicator definition

```
symbol_return(m)     = (symbol_close(m) / symbol_0930_open - 1) × 100
benchmark_return(m)  = (benchmark_close(m) / benchmark_0930_open - 1) × 100
relative_strength(m) = symbol_return(m) - benchmark_return(m)
```

Baseline is today's 09:30 candle open. Not previous close. Not minute-over-minute.
Not first-available-candle open.

## 5. Benchmark policy

Default: `US.QQQ`. The application configuration field is `[indicators.relative_strength].benchmark`, with environment override `MOO_RS_BENCHMARK`; the resolved full `Security` is passed into `RelativeStrengthConfig { benchmark, step_pp: 0.20 }`.
QQQ self-relative = 0.0 (Neutral). Missing QQQ open or price data leaves RS pending; there is no silent SPY fallback.

## 6. Session scope

RTH only: 09:30–15:59 America/New_York. Minute indices 0–389. Max 390 candles per session.

## 7. Normalized candle type

`MinuteCandle { security, trading_date, minute_index: 0..=389, open, high, low, close, volume, is_blank }`.
Blank candles preserved explicitly. Invalid OHLC rejected.

## 8. Engine API

`ingest_history(security, candles)` — initial K_1M history, sorted/deduped.
`ingest_update(candle)` — incremental UpdateKL.
`strip_for(security, visible_count)` — trailing heat strip.
`latest_value(security)` → `Option<f64>`.
`trading_date()` → `Option<TradingDate>`.

## 9. State model

Per-symbol candles stored at minute-indexed positions `[Option<MinuteCandle>; 390]`.
Per-symbol RS cells stored at `[Option<RelativeStrengthCell>; 390]`.
Benchmark has separate `benchmark_candles` array. `benchmark_open` from minute 0.

## 10. Event handling

History: filter valid RTH candles, sort by minute_index, deduplicate (latest wins).
Insert candles. Recompute RS for all affected minutes.
Update: insert single candle. Recompute that minute for symbol (and all symbols if benchmark).
Order independence: symbol-first vs benchmark-first produces same results.

No carry-forward. No tick finalization. No mutable "latest quote" state.

## 11. Missing/blank candle semantics

Both valid → Compute RS.
Missing symbol → MissingSymbol gap.
Missing benchmark → MissingBenchmark gap.
Both missing → MissingBoth gap.
Blank → treated as missing.

## 12. 11-level quantizer

`HeatLevel { Neg5..Pos5 }`. Uses `f64::round()` (IEC 60559 roundTiesToEven) on `value_pp / step_pp`.
Clamps to [-5, +5]. Default step = 0.20.

## 13. Heat glyph

Block density: ░(1), ▒(2), ▓(3), █(4), █+BOLD(5). ASCII fallback available.

## 14. Theme integration

`HeatPalette { negative, negative_strong, neutral, positive, positive_strong, gap }` per theme.
Deferred to Phase 325 (rendering).

## 15. Row layout

Watchlist: [marker][symbol][last][change%][heat strip]. Trailing window, right-aligned.
Deferred to Phase 325.

## 16. Module boundaries

`src/tui/relative_strength/` — mod, config, time, model, calculator, quantizer, engine, view.
Watchlist rendering outside, depends only on `view.rs`.

## 17. No new data path

Only inputs: existing `SymbolViewUpdated`, initial cached data, TUI tick, market state.
No direct OpenD, no Snapshot fallback, no per-symbol background task.

## 18. Implementation phases

- Phase 323 — Pure domain engine (BasicQuote) ← superseded
- Phase 324 — K_1M domain engine rebuild ← current
- Phase 325 — Theme and Watchlist row-tail rendering
- Phase 326 — Typed IPC K_1M snapshot/update stream
- Phase 327 — TUI K_1M ingestion (see `tui-relative-strength-ingestion.md`)
- Future phase — heat-strip rendering and theme roles

## Phase 328 Watchlist rendering

The heat strip is the final Watchlist table column. The renderer asks the prepared feature state for only the trailing cells that fit, preserving chronological left-to-right order, internal gaps, and omission of future minutes. Width is computed from the bordered Watchlist area after the fixed selection (4), symbol minimum (14), Last (10), Change% (10), and four table spacing columns. Widths below 8 omit the heat column rather than corrupting core fields. The detail panel renders the resolved benchmark dynamically, showing `RS vs QQQ: +N.NNpp` by default or `pending`.
