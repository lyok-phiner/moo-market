# RS Architecture Guide

## Overview

The RS subsystem computes minute-level Relative Strength metrics from OpenD BasicQuote data. It is structured as a **closed engine** with a stable public API, separated from the TUI presentation layer by a read-only query boundary.

## Module Layout

```text
src/app/runtime/
  ├── mod.rs                  Re-exports RSPipelineRuntime only
  ├── pipeline.rs             RSPipelineRuntime (public orchestration API)
  ├── engine.rs               RsEngine (private, all mutable domain state)
  ├── session.rs              SessionResolver (session/minute identity)
  └── rs_health.rs            RSLiveDiagnostics (health counters)

src/rs_store/                 RSStore (read-only query, private mutation)
src/rs_pipeline/              Incremental RS calculation pipeline
src/rs_runtime/               RSRuntimeCoordinator (legacy, unused)

src/tui/watchlist_charts/     Presentation adapters (read-only consumers)
  ├── series.rs               rs_series_from() — DaySeries → SeriesView
  └── panel.rs                build_rs_series() — calls rs_series()
```

## Data Flow

```text
OpenD BasicQuote
  │  update_timestamp: Option<f64> (Unix seconds)
  ▼
Daemon basic_quote_freshness()
  │  converts to DataFreshness.last_update_ms: i64 (milliseconds)
  ▼
SymbolView.freshness: Option<DataFreshness>
  │  IPC transport
  ▼
TUI: feed_rs_pipeline()          [src/tui/app.rs]
  │  extracts last_update_ms or falls back to SystemTime::now()
  │  truncates to minute boundary
  │  constructs NormalizedMarketEvent
  ▼
RSPipelineRuntime::process_normalized_event()
  │  orchestrates:
  │  1. SessionResolver::for_timestamp() → SessionId + minute identity
  │  2. RsEngine::aggregate_event() → BarAggregator ingests
  │  3. (on rollover) RsEngine::ingest_bar() → SessionCache insert
  │  4. (on rollover) symmetric matching:
  │     - tracked bar available? → check benchmark bar
  │     - benchmark bar available? → check tracked bars
  │  5. (on match) RsEngine::compute_rs() → RSStore insert
  ▼
Private RsEngine
  ├── BarAggregator     minute aggregation
  ├── SessionCache      minute bar storage
  ├── matching           tracked/benchmark matching + duplicate suppression
  ├── IncrementalRS     RS calculation
  └── RSStore           RS sample storage
  │
  ▼ (read-only query)
RSPipelineRuntime::rs_series(&Symbol)
  │
  ▼
panel.rs::build_rs_series()
  │
  ▼
series.rs::rs_series_from() → SeriesView → render_chart()
```

## Public API (RSPipelineRuntime)

| Method | Purpose | Category |
|--------|---------|----------|
| `new()` | Constructor | Lifecycle |
| `reset()` | Clear all state | Lifecycle |
| `start_session(session_id)` | Initialize trading session | Lifecycle |
| `is_session_active()` | Check session state | Query |
| `add_tracked_symbol(tracked, benchmark)` | Register symbol pair | Registration |
| `process_normalized_event(event)` | Ingest market event | Ingest |
| `rs_series(&Symbol)` → `Option<&DaySeries>` | Query RS samples | Query |
| `health_snapshot()` → `String` | Diagnostics | Diagnostics |

## Private API (RsEngine — not accessible externally)

| Method | Purpose |
|--------|---------|
| `start_session(session_id)` | Initialize SessionCache + Aggregator |
| `is_session_active()` | Check session state |
| `add_tracked_symbol(tracked, benchmark)` | Register pair |
| `aggregate_event(event)` | Bar aggregation |
| `ingest_bar(bar)` | SessionCache insert |
| `has_bar(symbol, minute)` | SessionCache lookup |
| `compute_rs(tracked, benchmark, minute)` | RS calculation + RSStore insert |

## SessionResolver

`SessionResolver::for_timestamp(UtcMillis)` resolves a market timestamp into a `SessionId` using US Eastern timezone rules and DST. It is the single authority for session identity.

## Timestamp Provenance (Verified Live)

```text
BasicQuote.update_timestamp: f64 (Unix seconds)
  → * 1000 → i64 milliseconds
  → DataFreshness.last_update_ms: Option<i64>
  → SymbolView.freshness.last_update_ms
  → NormalizedMarketEvent.timestamp_ms: u64 (truncated to minute)
```

Live evidence (RS-ARCH-008): 116/116 events carried market timestamps. `SystemTime::now()` fallback was NOT used.

## Health Diagnostics

Enable via `MOO_RS_HEALTH_LOG=1`. The `health_snapshot()` method outputs counters for:
- Session state, tracked symbols
- Event counts by symbol
- Aggregation and rollover counts
- Tracked/benchmark bar counts
- Matched pairs and RS sample counts
- Store symbol/sample counts
- Timestamp provenance counters

## Adding a Tracked Symbol

```rust
let sym = Symbol::parse("US.AAPL").unwrap();
let bench = Symbol::parse("QQQ").unwrap();
runtime.add_tracked_symbol(sym, bench);
```

Called from `App::init_rs_pipeline()` after the watchlist is loaded.

## Querying RS Data (from presentation)

```rust
// panel.rs — the only production caller
let series: Option<&DaySeries<RS1mSample>> = app.rs_runtime.rs_series(&symbol);
```

Presentation must NOT call `rs_store()` (deprecated and removed) or access `RSStore`, `SessionCache`, `BarAggregator`, or `computed_pairs` directly.

## Extending

### New RS metric
Add logic in `engine.rs` or domain calculator. Store via engine-owned `RSStore`. Expose through `rs_series()`.

### New benchmark/session
Configure at `session.rs` (SessionResolver). Do not hardcode in App or RsEngine.

### New chart
Consume `rs_series()` or `SeriesView`. Do not access RSStore.

## Testing

Key test files:
- `src/app/runtime/pipeline.rs` — `benchmark_rollover_first_then_tracked_rollover_produces_valid_rs` (matching order)
- `src/app/runtime/rs_health.rs` — snapshot counter tests
- `src/tui/watchlist_charts/` — presentation adapter tests

Live validation:
```bash
MOO_RS_HEALTH_LOG=1 timeout 180 ./target/debug/moo-tui --socket /tmp/moo.sock --group ETF 2>&1 | tee /tmp/rs-health.log
grep "matched_pairs\|samples_valid\|store_symbol" /tmp/rs-health.log
```
