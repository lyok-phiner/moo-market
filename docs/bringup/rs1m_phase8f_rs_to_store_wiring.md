# RS1m Phase 8.F — RS Calculation → RSStore Wiring

## Data Flow

```text
RSCalculator
    ↓
RS1mSample { Valid | Missing* | value }
    ↓
RSPipelineRuntime::store_rs_sample(tracked, minute, sample)
    ↓
RSStore::insert_sample(tracked, minute, sample)
    ↓
InsertOutcome { Inserted | Replaced | Unchanged }
```

## Method

```rust
RSPipelineRuntime::store_rs_sample(
    tracked: Symbol,
    minute: MinuteIndex,
    sample: RS1mSample,
) -> InsertOutcome
```

## Boundary

| Component | Connected? |
|-----------|-----------|
| RS Calculator → RSStore | ✅ YES (this phase) |
| RSStore → DataProvider | ❌ NO |
| RSStore → TUI | ❌ NO |
