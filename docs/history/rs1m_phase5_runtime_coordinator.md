# RS1m Phase 5.4 — RS Runtime Coordinator

```text
Completed OneMinuteBar (tracked or benchmark)
        │
        ▼
RSRuntimeCoordinator
  on_tracked_bar(cache, rs_store, tracked, minute)
  on_benchmark_bar(cache, rs_store, benchmark, minute)
        │
        ├── IncrementalRSUpdatePipeline (read SessionCache)
        └── RSStore::insert_sample() (commit result)
        │
        ▼
RuntimeUpdateOutcome { tracked, minute, inserted, status }
```

- `RSRuntimeCoordinator` is the single runtime entry point.
- Wires: SessionCache (read) → IncrementalRSUpdatePipeline → RSStore (write).
- `on_benchmark_bar` updates all tracked symbols that depend on that benchmark.
- Benchmark mappings are managed by the coordinator (`set_benchmark`, `remove_tracked`).
- No SessionCache mutation, no Calculator changes.
