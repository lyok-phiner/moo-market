# RS1m Phase 4.3.3 — One-Minute Bar Aggregator

```text
NormalizedMarketEvent (tick/quote)
        │
        ▼
BarAggregator::ingest()
        │
        ├── MinuteBucket (per symbol-minute)
        │     open / high / low / close / volume / tick_count
        │
        ├── on minute rollover → RolloverOutcome { OneMinuteBar, tick_count }
        │
        └── finalize_all() → Vec<RolloverOutcome>
```

- `MinuteBucket` accumulates OHLCV for one symbol within one minute bucket.
- `BarAggregator` manages concurrent symbol buckets in a `HashMap<String, MinuteBucket>`.
- Minute boundaries are determined by UTC millisecond timestamps (60s alignment).
- Rollover produces a validated `OneMinuteBar` and clears the old bucket.
- Non-price events (acks, connection status) are silently ignored.
- No SessionCache, Calculator, BenchmarkRegistry, subscription, or TUI dependency.
