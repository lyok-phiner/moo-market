# RS1m Phase 6.1 — TUI RS Data Provider

```text
RSStore (computed RS1mSample data)
        │ read-only query
        ▼
RSCurveDataProvider
  query(symbol, range) → CurveSnapshot
  query_full(symbol)
  has_data(symbol)
  symbols()
        │
        ▼
TUI rendering (read-only, no direct RSStore access)
```

- `RSCurveDataProvider` is the sole bridge between RSStore and TUI.
- TUI never reads RSStore directly.
- `CurveSnapshot`: immutable container with symbol, range, samples, min/max/last value.
- `VisibleRange`: viewport window definition (start_minute, end_minute).
- Read-only API: no mutation methods on the provider.
- No drawing, terminal rendering, colors, or interaction is included.
