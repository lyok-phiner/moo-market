# RS1m Phase 7.D — Event Flow Audit

## Event Sources

| Source | Format | Producer | Consumer | Direction |
|--------|--------|----------|----------|-----------|
| OpenD push callback | Raw protobuf binary | OpenD connection | `CallbackAdapter::on_push_data()` | External → Adapter |
| OpenD subscription ack | Raw protobuf binary | OpenD connection | `CallbackAdapter::on_subscription_ack()` | External → Adapter |
| OpenD connection status | Connection event | ConnectionManager | `CallbackAdapter::on_connection_status()` | Connection → Adapter |
| Bar rollover | `RolloverOutcome` | `BarAggregator::ingest()` | `ingest_completed_bar()` | Aggregator → Ingestion |
| Session reset | Signal | Application | `RSPipelineRuntime::reset()` | App → Runtime |

## Event Transformations

### Path 1: Market Data → Normalized Event

```text
Raw bytes (Vec<u8>)
    │
    ▼
CallbackAdapter::on_push_data(security, sub_type, data)
    │
    ├── Creates CallbackEvent::PushData
    └── Dispatches to CallbackDispatcher
    │
    ▼
CallbackRegistration::on_event(CallbackEvent)
    │
    ▼
EventNormalizer::normalize(security, sub_type, data)
    │
    ├── normalize_security() → uppercase, trim, validate
    ├── normalize_sub_type() → lowercase, validate known types
    ├── timestamp_ms = SystemTime::now()
    └── payload parsing → NormalizedPayload
    │
    ▼
NormalizedMarketEvent { security, sub_type, timestamp_ms, payload }
```

**Ordering**: Events are processed in the order they arrive from OpenD.
**Duplication**: OpenD may deliver duplicate pushes; each produces a separate NormalizedMarketEvent.
**Loss**: If the normalizer fails (invalid security/sub_type), the event is dropped with an error.

### Path 2: Normalized Event → OneMinuteBar

```text
NormalizedMarketEvent
    │
    ▼
BarAggregator::ingest(event)
    │
    ├── Extract price + volume from QuoteData or TradeData payload
    ├── Calculate minute_ts from timestamp_ms (UTC minute-aligned)
    ├── If no bucket for (security, minute_ts): create MinuteBucket
    ├── If same minute: update OHLCV
    └── If different minute: rollover → RolloverOutcome { OneMinuteBar, tick_count }
```

**Ordering**: Events must arrive in chronological order within a symbol for correct OHLCV.
**Duplication**: Same symbol/minute produces correct update (second event updates same bucket before rollover).
**Loss**: Non-price events (acks, connection status) are silently ignored.
**Out-of-order**: An older timestamp after a newer timestamp causes a rollover of the newer minute, which produces an incorrect bar. The aggregator does not reorder.

### Path 3: Completed Bar → SessionCache → RS1mSample

```text
RolloverOutcome { bar: OneMinuteBar }
    │
    ▼
ingest_completed_bar(cache, bar)
    │
    ├── SessionCache::insert_bar(bar)
    │   ├── Validates session_id matches
    │   ├── Validates timestamp is within regular session hours
    │   └── InsertOutcome { Inserted | Replaced | Unchanged }
    │
    ▼
IncrementalRSUpdatePipeline::update_minute(cache, tracked, benchmark, minute)
    │
    ├── MinuteAligner::align → get_bar(tracked), get_bar(benchmark)
    ├── If both present: calculate_rs1m(tracked_bar, benchmark_bar)
    │   ├── Validates same minute
    │   ├── Validates tracked != benchmark
    │   └── Returns RS1mSample { Valid | value }
    ├── If only tracked: RS1mSample { MissingBenchmarkBar }
    ├── If only benchmark: RS1mSample { MissingTrackedBar }
    └── If neither: RS1mSample { MissingBothBars }
    │
    ▼
RSStore::insert_sample(tracked, minute, sample)
    │
    └── InsertOutcome { Inserted | Replaced | Unchanged }
```

**Ordering**: Tracked and benchmark bars must both arrive for the same minute before a Valid sample can be computed.
**Duplication**: A second bar for the same symbol/minute replaces the first. The RS pipeline recalculates on demand.
**Loss**: If a bar arrives but its counterpart never arrives for that minute, the sample remains Missing*Bar.
**Rollover timing**: The actual minute rollover happens when the first event of the NEXT minute is ingested. This means the previous minute's bar may be based on the last tick/quote of that minute, which is correct.

### Path 4: RSStore → TUI Widget

```text
update_widget() [called after each rollover + calculation]
    │
    ├── RSCurveDataProvider::new(rs_store.clone())
    │   └── Takes an immutable snapshot of the store
    │
    ├── provider.query_full(&tracked_symbol)
    │   └── CurveSnapshot { symbol, range, samples[], min, max, last }
    │
    ├── CurveLayout::from_snapshot(snapshot, viewport)
    │   └── CoordinateMapper + Vec<MappedPoint>
    │
    ├── CurveRenderer::render(&layout)
    │   └── RenderBuffer { lines, width, height }
    │
    └── CurveWidget::set_buffer(buffer)
        └── WidgetState: Ready
```

**Ordering**: Widget updates happen after each completed bar. The TUI redraws at its own pace.
**Duplication**: Multiple rapid bar completions may produce multiple widget updates. The last one wins.
**Loss**: If the TUI doesn't poll/render between two widget updates, the intermediate frame is lost (acceptable).

### Path 5: Session Reset

```text
RSPipelineRuntime::reset()
    │
    ├── session_cache = None        → SessionCache dropped
    ├── aggregator = None           → BarAggregator dropped
    ├── rs_store.clear()            → RSStore emptied
    ├── data_provider = None        → RSCurveDataProvider dropped
    ├── curve_widget.clear()        → WidgetState: Empty
    └── tracked_symbols cleared()
    │
    ▼
start_session(new_sid)
    │
    ├── session_cache = SessionCache::new(sid)
    ├── aggregator = BarAggregator::new(label)
    └── is_session_active() = true
```

**Ordering**: Reset first clears everything, then re-initializes.
**Duplication**: Double reset is safe (second reset on already-clear state).
**Loss**: All previous session data is intentionally discarded.

## End-to-End Sequence

```text
Time │ Event
─────┼─────────────────────────────────────────────────────────────
t0   │ Market opens. Application calls start_session(session_id).
t1   │ First quote for AAPL arrives via OpenD callback.
     │ → CallbackAdapter::on_push_data("AAPL", "BasicQuote", data)
     │ → EventNormalizer::normalize() → NormalizedMarketEvent
     │ → BarAggregator::ingest() → MinuteBucket[AAPL, minute=0] created
     │   (no rollover yet)
t2   │ First quote for QQQ (benchmark) arrives.
     │ → BarAggregator::ingest() → MinuteBucket[QQQ, minute=0] created
t3   │ More quotes for both AAPL and QQQ at minute 0.
     │ → BarAggregator update → OHLC updated
t4   │ First quote for minute 1 arrives.
     │ → BarAggregator::ingest() detects minute rollover
     │ → RolloverOutcome { bar: OneMinuteBar(minute=0, AAPL) }
     │ → ingest_completed_bar(cache, bar)
     │ → IncrementalRSUpdatePipeline::update_minute(AAPL, QQQ, minute=0)
     │ → calculate_rs1m() → RS1mSample::Valid { value }
     │ → RSStore::insert_sample(AAPL, 0, sample)
     │ → update_widget() → CurveWidget updated
t5   │ Minute 1 quote for QQQ arrives.
     │ → Bucket for minute 1 created for QQQ
     │ → Processing continues...
t6   │ Market closes. Session ends.
     │ → RSPipelineRuntime::reset()
     │ → All session state cleared
```

## Failure Scenarios

| Scenario | Impact | Recovery |
|----------|--------|----------|
| Benchmark bar never arrives for minute N | RS sample for minute N = MissingBenchmarkBar | When benchmark bar arrives later, recalculation produces Valid |
| Tracked bar arrives late (after benchmark) | Same — sample was MissingTrackedBar, now becomes Valid | Automatic on next calculation |
| OpenD callback delivers out-of-order | Aggregator creates incorrect OHLCV for the affected minute | No recovery; data is corrupted for that minute |
| Normalizer fails | Event is dropped | Lost event; no recovery |
| Session reset mid-day | All current data lost | Application must call start_session() to begin new session |
| Duplicate callback (same symbol/minute/price) | Bar aggregator update is idempotent (same OHLC → same values) | No issue |
| Widget not rendered between updates | Intermediate frame is skipped | Last frame is always current |

## Event Loss Analysis

| Path | Loss Possible? | Impact | Acceptable? |
|------|---------------|--------|-------------|
| Callback → Normalizer | Yes (if normalization fails) | Single event | Yes (rare) |
| Normalizer → Aggregator | No (bounded HashMap) | — | N/A |
| Aggregator → SessionCache | Yes (if session validation fails) | Single bar | Yes (session mismatch is valid rejection) |
| SessionCache → RS calculation | No (immediate) | — | N/A |
| RS calculation → RSStore | No (immediate insert) | — | N/A |
| RSStore → Widget | Yes (if widget update is skipped by TUI frame rate) | One render frame | Yes (last frame always current) |

## Ordering Guarantees

| Component | Guarantee | Mechanism |
|-----------|-----------|-----------|
| BarAggregator | Per-symbol chronological | HashMap<symbol, MinuteBucket> ensures single active bucket per symbol |
| SessionCache | Per-minute slot | DaySeries has exactly 390 minute-indexed slots per symbol |
| RSStore | Per-symbol per-minute | DaySeries slot replaces on same index |
| CurveLayout | Minute-order iteration | iter_present() returns in minute order, not arrival order |
| CurveWidget | Last-write-wins | set_buffer() replaces previous buffer |

## Verdict

All event flows documented with:
- ✅ Producer identified
- ✅ Consumer identified
- ✅ Transformation documented
- ✅ Ordering semantics documented
- ✅ Duplication handling documented
- ✅ Loss scenarios documented
- ✅ Failure recovery documented
