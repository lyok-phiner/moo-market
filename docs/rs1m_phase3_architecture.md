# RS1m Phase 3 Architecture

```text
BenchmarkRegistry
        │ resolve(tracked)
        ▼
application orchestration ─── benchmark symbol ───▶ SessionCache
                                                   ├── BarStore
                                                   │     └── Symbol -> DaySeries<OneMinuteBar>
                                                   ├── MinuteAligner
                                                   └── RsStore
                                                         └── Symbol -> DaySeries<RS1mSample>
                                                                  ▲
                                                                  │
                                                   stateless calculate_rs1m()
```

- `SessionCache` is the sole owner of current-session bars and RS samples.
- `BenchmarkRegistry` remains external and is never stored in the cache.
- `Rs1mCalculator` remains zero-state; `SessionCache` calls the Phase 2 free
  function after exact alignment.
- `MarketDate` + `SessionId` are explicit and immutable. No current-time
  inference occurs.
- Phase 3 models the normal US regular session from 09:30 through 15:59,
  exactly 390 minute slots. Timestamp values identify interval starts and are
  UTC Unix milliseconds.
- `MinuteIndex` centrally maps timestamps and rejects non-minute, pre-open, and
  post-close values. DST is deterministic: winter uses UTC-5 and summer UTC-4;
  fixed winter/summer tests cover both mappings.
- `DaySeries<T>` is a fixed 390-slot vector. Insert/get/replace are O(1)
  indexed operations; iteration is always minute order. Same-slot equal values
  return `Unchanged`; differing values return `Replaced`.
- Bars are keyed by `Symbol -> DaySeries<OneMinuteBar>`. Samples are keyed by
  tracked `Symbol -> DaySeries<RS1mSample>`. Missing samples contain no numeric
  value. Tracked-only, benchmark-only, neither, and valid transitions are
  explicit.
- Duplicate minutes replace rather than append. Recalculation replaces the
  complete immutable sample in the same minute slot. Arrival order does not
  affect the final state after explicit calculation.
- Concurrency policy remains synchronous single-owner/event-loop ownership;
  no `Arc<Mutex>`, channels, workers, or interior mutability were added.
- No holidays, early closes, multi-day storage, persistence, adapters, live
  ingestion, or TUI rendering are implemented. Regular-session assumptions are
  intentionally limited until a future calendar phase.
- `moo_domain::ETF25` remains a compatibility name for the authoritative
  26-symbol benchmark universe; the application 25-sector list derives from it.
