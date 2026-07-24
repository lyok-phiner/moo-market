# RS1m Phase 5.3 — RS1m Result Store

```text
RSCalculationPipeline / IncrementalRSUpdatePipeline
        │
        ▼ RS1mSample
        │
RSStore::insert_sample(symbol, minute, sample)
        │
        ▼
HashMap<Symbol, DaySeries<RS1mSample>>  (390 slots per symbol)
```

- `RSStore` is the sole owner of computed `RS1mSample` history.
- Each symbol has a `DaySeries<RS1mSample>` with exactly 390 slots.
- Replace-on-same-minute semantics: inserting for the same (symbol, minute)
  returns `Replaced` or `Inserted`.
- Read-only query: `get_sample(symbol, minute)`, `series(symbol)`.
- No SessionCache, Calculator, rendering, or persistence dependency.
