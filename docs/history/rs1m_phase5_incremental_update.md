# RS1m Phase 5.2 — RS1m Incremental Update Pipeline

```text
BarAggregator (new OneMinuteBar for minute N)
        │
        ▼
IncrementalRSUpdatePipeline
        │
        ├── on_tracked_bar(cache, tracked, benchmark, N)
        │     → compute one minute only
        │
        └── on_benchmark_bar(cache, benchmark, [affected_tracked...], N)
              → compute for each affected tracked symbol at minute N
        │
        ▼
IncrementalUpdateResult { tracked, benchmark, minute, sample, replaced }
```

- Only the affected minute is recomputed — no full 390-minute pass.
- `IncrementalRSUpdatePipeline` is stateless (zero fields).
- Calculator remains stateless (Phase 2 `calculate_rs1m`).
- SessionCache is read-only.
- `on_benchmark_bar` accepts a list of affected tracked symbols to update.
