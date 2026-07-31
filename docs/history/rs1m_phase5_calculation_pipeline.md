# RS1m Phase 5.1 — RS1m Calculation Pipeline

```text
SessionCache (read-only)
        │
        ▼
RSCalculationPipeline
  compute_for_symbol(cache, tracked, benchmark)
        │
        ├── iterate minutes 0..389
        ├── get_bar(tracked, minute) + get_bar(benchmark, minute)
        ├── if both present → calculate_rs1m() (stateless Phase 2 calculator)
        ├── if tracked missing → MissingTrackedBar
        ├── if benchmark missing → MissingBenchmarkBar
        └── if both missing → MissingBothBars
        │
        ▼
Vec<RS1mSample> (390 entries)
```

- `RSCalculationPipeline` is stateless (zero fields).
- Reads from `SessionCache` read-only through the `SessionCacheReader` trait.
- Calculator remains stateless (Phase 2 `calculate_rs1m`).
- Benchmark resolution is done externally and passed in.
- Every minute produces exactly one `RS1mSample` — either valid or explicit status.
