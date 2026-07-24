# RS1m Phase 8.E — SessionCache → RS Calculation Wiring

## Data Flow

```text
SessionCache (read-only)
    ↓
IncrementalRSUpdatePipeline::update_minute(cache, tracked, benchmark, minute)
    ↓
MinuteAligner → get_bar(tracked), get_bar(benchmark)
    ↓
calculate_rs1m() (stateless Phase 2 calculator)
    ↓
RS1mSample { Valid | Missing* | value }
```

## Boundary

| Component | Connected? |
|-----------|-----------|
| SessionCache → RS Calculator | ✅ YES (this phase) |
| RS Calculator → RSStore | ❌ NO |
| RS Calculator → TUI | ❌ NO |

## Method

```rust
RSPipelineRuntime::compute_rs_for_minute(tracked, minute) -> Option<RS1mSample>
```

- Reads bars from SessionCache
- Looks up benchmark from tracked symbols list
- Calls incremental RS pipeline
- Returns sample without storing
