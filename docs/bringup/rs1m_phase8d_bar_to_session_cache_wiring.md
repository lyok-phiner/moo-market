# RS1m Phase 8.D — OneMinuteBar → SessionCache Wiring

## Data Flow

```text
BarAggregator rollover
    ↓
RolloverOutcome { bar: OneMinuteBar }
    ↓
RSPipelineRuntime::ingest_bar_to_session_cache(bar)
    ↓
ingest_completed_bar(cache, bar)
    ↓
SessionCache::insert_bar()
    ↓
BarStore → DaySeries<OneMinuteBar> (per Symbol, 390 slots)
    ↓
InsertOutcome { Inserted | Replaced | Unchanged }
```

## Boundary

| Component | Connected? |
|-----------|-----------|
| Aggregator → SessionCache | ✅ YES (this phase) |
| SessionCache → RS pipeline | ❌ NO |
| SessionCache → RSStore | ❌ NO |
| SessionCache → TUI | ❌ NO |
