# Relative Strength Heatmap — Authoritative Technical Design

## 1. Status

This document is the authoritative design for the TUI relative-strength heatmap.

Implementation agents must follow this design unless a later approved phase explicitly changes it.

## 2. User-visible objective

Append a compact one-minute relative-strength heat strip at the right end of each Watchlist symbol row.

## 3. Official moomoo data sources

### 3.1 BasicQuote is the v1 source

The official `BasicQot` provides: `Security`, `updateTime`, `openPrice`, `curPrice`. The project already subscribes to BasicQuote and routes it through `SymbolViewUpdated`.

v1 reuses the existing BasicQuote path: OpenD → daemon cache → `SymbolViewUpdated` → TUI `RelativeStrengthEngine`.

### 3.2 Real-time K_1M is deferred

Moomoo supports real-time one-minute candlestick subscription (`SubType_KL_1Min`). It is deferred to avoid additional subscription overhead.

### 3.3 Market state

U.S. regular trading is the `AFTERNOON` market state. The relative-strength engine only advances regular-session minute cells while U.S. market state is regular trading.

## 4. Indicator definition

```
symbol_return(m)     = (symbol_price(m) / symbol_open - 1) × 100
benchmark_return(m)  = (benchmark_price(m) / benchmark_open - 1) × 100
relative_strength(m) = symbol_return(m) - benchmark_return(m)
```

Units are percentage points. Baseline is today's regular-session open. Not previous close, not minute-over-minute.

## 5. Benchmark policy

Default: `US.SPY`. Typed config with `RelativeStrengthConfig { benchmark, level_step_pp: 0.20, stale_after: 90s, max_completed_minutes: 390 }`.

Feed ownership: reuse existing SPY BasicQuote lease if present, otherwise acquire through `EnsureSymbolFeeds`/`FeedLease` path. FeedLeaseTable deduplication ensures one effective subscription.

If SPY appears in Watchlist: SPY return - SPY return = 0, heat strip is neutral.

## 6. Why v1 samples BasicQuote instead of building minute bars

Reuses existing live feed, no new daemon feed type, no duplicate subscriptions, O(1) quote updates. Limitation: v1 begins collecting when TUI starts, does not reconstruct earlier session minutes.

## 7. Time model

Typed `SessionMinute { trading_date: TradingDate, minute_index: u16 }`. Valid indices: 0 (09:30) through 389 (15:59). Timezone authority: `America/New_York` (UTC-5/-4).

Quote `updateTime` assigns quote events to a trading date/minute. TUI tick finalizes elapsed minutes and inserts gap cells. Missing `updateTime` quotes are not used as heatmap samples.

## 8. Raw-state model

```rust
RelativeStrengthEngine { config, session, benchmark_latest, symbols: HashMap<Security, SymbolRSState> }
QuoteSample { trading_date, session_minute, received_at, exchange_time, open_price, last_price }
SymbolRSState { latest, completed: VecDeque<RelativeStrengthCell>, provisional }
RelativeStrengthCell { minute, value_pp, level, quality }
CellQuality { Complete, StaleSymbol, StaleBenchmark, MissingSymbol, MissingBenchmark }
```

## 9. Event handling

Quote events: parse `open_price`/`last_price`/`update_time`, update latest sample, recompute provisional cell. Provisional is recomputed when either side changes → event order cannot affect result.

Minute tick: finalize newly elapsed minutes. Require samples ≤ 90s old. Late events update only current provisional minute.

## 10. Session lifecycle

Before open: no cells. During session: completed + one provisional. At/after 16:00: freeze. New trading date: clear state, retain config. TUI restart: empty strip.

## 11. Freshness

At minute finalization, carry forward latest sample only if `boundary_time - sample.exchange_time ≤ 90s`. Otherwise gap.

## 12. 11-level quantizer

`HeatLevel { Neg5..Neg1, Neutral, Pos1..Pos5 }`. Formula: `clamp(round(value_pp / 0.20), -5, +5)`. Boundaries: Neg5 < -0.90, Pos5 ≥ +0.90, step 0.20.

## 13. Heat glyph and sign design

Block density glyphs: 1=`░`, 2=`▒`, 3=`▓`, 4=`█`, 5=`█`+BOLD. Sign indicated by theme color (negative red, positive green, neutral gray) plus glyph density.

## 14. Theme integration

`HeatPalette { negative, negative_strong, neutral, positive, positive_strong, gap }` in each `TuiTheme`.

## 15. Row layout

Watchlist columns: `[marker][symbol][last][change%][heat strip]`. Heat column gets remaining width. Trailing window. Min width 5 to show strip.

## 16. Prepared render model

`RelativeStrengthHeatStrip { visible_cells, latest_value_pp, latest_quality }`. `HeatRenderCell { level, quality, provisional }`. Renderer only chooses trailing slice and creates spans.

## 17. Detail-panel integration

Add `RS vs SPY: +0.42 pp` to Selected Symbol Detail. Deferred to integration phase.

## 18. Module boundaries

```
src/tui/relative_strength/
    mod.rs, config.rs, time.rs, model.rs, calculator.rs, quantizer.rs, engine.rs, view.rs
```

Watchlist rendering remains outside and depends only on `view.rs`.

## 19. No new data path in v1

Only inputs: existing `SymbolViewUpdated`, initial cached data, TUI tick, market state.

## 20. Implementation phases

- Phase 323 — Pure domain engine (this phase)
- Phase 324 — TUI data integration and benchmark lease
- Phase 325 — Theme and Watchlist row-tail rendering
- Phase 326 — Real market validation and calibration

## 21. Official documentation references

- Moomoo API Doc v10.8 — Quotation Definitions / BasicQot
- Moomoo API Doc v10.8 — Subscribe and Unsubscribe
- Moomoo API Doc v10.8 — Real-time Candlestick Callback (K_1M deferred)
- Moomoo API Doc v10.8 — Get global market status
- Moomoo API Doc v10.8 — Market State (U.S. regular = AFTERNOON)
- Moomoo API Doc v10.8 — Authorities and Quota
