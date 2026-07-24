# RS1m Phase 8.C — Normalized Event to One-Minute Bar Wiring

## Data Flow

```text
Raw market data
    ↓
OpenDLifecycle::process_push_data(security, sub_type, data)
    ↓
EventNormalizer::normalize()
    ↓
NormalizedMarketEvent
    ↓
RSPipelineRuntime::aggregate_normalized_event(&event)
    ↓
BarAggregator::ingest()
    ↓
Option<RolloverOutcome> { bar: OneMinuteBar, tick_count }
```

The pipeline stops at the completed bar. No SessionCache, RS calculation, RSStore, or TUI update is triggered.

## Wire Path

| Source | Method | Destination | Type |
|--------|--------|-------------|------|
| `App` | `ingest_market_data()` | Normalizer | Raw → Normalized |
| `RSPipelineRuntime` | `aggregate_normalized_event()` | Aggregator | Normalized → Bar |

## Boundary

| Component | Connected? |
|-----------|-----------|
| Normalizer → Aggregator | ✅ YES (this phase) |
| Aggregator → SessionCache | ❌ NO |
| Aggregator → RS pipeline | ❌ NO |
| Aggregator → RSStore | ❌ NO |
| Aggregator → TUI | ❌ NO |
