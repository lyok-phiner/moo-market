# RS1m Phase 4.4.1 — SessionCache Event Ingestion

```text
BarAggregator (completed OneMinuteBar)
        │
        ▼
ingest_completed_bar()
        │
        ▼
SessionCache::insert_bar()
        │
        ├── DaySeries<OneMinuteBar> (per symbol, 390 slots)
        │
        └── InsertOutcome { Inserted | Replaced | Unchanged }
```

- `SessionCache` is the sole owner of intraday minute history.
- Completed `OneMinuteBar` objects from `BarAggregator` are ingested through
  `ingest_completed_bar()`.
- Same-minute bars replace previous ones (idempotent).
- Cross-session bars are rejected.
- No RS calculation, rendering, replay, or persistence is triggered by ingestion.
