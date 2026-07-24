# RS1m Phase 7.A — Architecture Ownership Audit

## 1. Audit Method

The audit was performed by:

1. Inspecting every state-bearing type across all RS1m modules:
   - `src/opend_connection/` — connection state
   - `src/subscription/` — subscription lifecycle
   - `src/opend_callback/` — callback adapter
   - `src/normalizer/` — event normalizer
   - `src/bar_aggregator/` — one-minute bar aggregation
   - `crates/moo-domain/` — SessionCache, DaySeries, MinuteIndex, domain contracts
   - `src/session_cache_ingestion/` — bar ingestion
   - `src/session_cache_query/` — read-only query interface
   - `src/rs_pipeline/` — calculation pipelines
   - `src/rs_store/` — RS result store
   - `src/rs_runtime/` — runtime coordinator
   - `src/tui_rs_data/` — TUI data provider
   - `src/tui_curve/` — curve layout
   - `src/tui_renderer/` — curve renderer
   - `src/tui/rs_widget/` — curve widget
   - `src/tui/screen/` — screen integration
   - `src/app/runtime/` — end-to-end runtime

2. For each type, documenting:
   - creation site
   - ownership classification
   - read/mutation paths
   - reset/destruction paths
   - clone/shared ownership behavior

3. Cross-referencing actual `use` statements, method signatures, and field types.

4. No production behavior was changed. No APIs were modified.

## 2. Ownership Matrix

See `rs1m_phase7a_ownership_matrix.md`.

## 3. Lifetime Matrix

| Lifetime Class | Types |
|---|---|
| Process | `ConnectionManager`, `CallbackDispatcher`, `EventNormalizer`, `RSCalculationPipeline`, `IncrementalRSUpdatePipeline`, `RSRuntimeCoordinator`, `CurveRenderer`, `CurveWidget`, `RefreshScheduler`, `RSPipelineRuntime` |
| Connection | `ConnectionState`, `OpenDConnection`, `SafeOpenDConnection` |
| Subscription | `SubscriptionState`, `SubscriptionRequest`, `RetryState` |
| Session | `SessionCache`, `BarAggregator`, `BarStore`, `RsStore` (domain), `RSStore` (app), `RSCurveDataProvider` |
| Minute | `MinuteBucket` |
| Call | `ConnectionError`, `SubscriptionOutcome`, `RetryDecision`, `ResubscriptionPlan`, `SubscriptionSnapshot`, `CallbackEvent`, `NormalizedMarketEvent`, `NormalizerError`, `RolloverOutcome`, `InsertOutcome`, `IngestionOutcome`, `RSCalculationOutcome`, `IncrementalUpdateResult`, `RuntimeUpdateOutcome`, `CurveSnapshot` |
| Frame | `ViewportLayout`, `CurveLayout`, `RenderBuffer` |
| Variable | `Symbol`, `UtcMillis`, `OneMinuteBar`, `RS1mSample`, `Rs1mValue` |
| Snapshot | `SessionSnapshot`, `ExponentialBackoffRetry`, `RSCurvePanelConfig` |
| Borrow | `DaySeriesView<'a, T>`, `SessionCacheReader` |
| Registration | `ListenerId` |

## 4. Ownership Flow Diagrams

### Session startup

```text
Application (main thread)
  │ owns & creates
  ▼
RSPipelineRuntime::new()
  │ owns
  ├── RSStore (empty)
  ├── CurveWidget (Empty)
  ├── IncrementalRSUpdatePipeline (stateless)
  ├── RSRuntimeCoordinator (empty benchmark map)
  └── Vec<(Symbol, Symbol)> (empty tracked symbols)
  
  │ start_session(sid)
  ▼
  ├── SessionCache::new(sid)          ─── unique owner: runtime
  ├── BarAggregator::new(label)       ─── unique owner: runtime
  ├── RSStore::clear()                ─── resets stored data
  └── is_session_active() → true
```

### Completed bar flow

```text
BarAggregator (owned by runtime)
  │ ingest() → RolloverOutcome { bar: OneMinuteBar }
  ▼
ingest_completed_bar(cache, bar)     ─── immutable bar moved into SessionCache
  │ SessionCache::insert_bar()
  ▼
BarStore::insert(minute, bar)        ─── owned by SessionCache
  │
IncrementalRSUpdatePipeline           ─── stateless, reads cache via &SessionCacheReader
  │ update_minute() → RS1mSample
  ▼
RSStore::insert_sample(sym, min, s)  ─── app RSStore, owned by runtime
  │
update_widget()
  │ RSCurveDataProvider::new(rs_store.clone())  ─── snapshot
  │   .query_full() → CurveSnapshot
  │ CurveLayout::from_snapshot() → CurveLayout
  │ CurveRenderer::render() → RenderBuffer
  ▼
CurveWidget::set_buffer(buf)         ─── consumed by widget
```

### Session reset

```text
RSPipelineRuntime::reset()
  │
  ├── session_cache = None          ─── SessionCache dropped
  ├── aggregator = None             ─── BarAggregator dropped
  ├── rs_store.clear()              ─── all samples removed
  ├── data_provider = None          ─── RSCurveDataProvider dropped
  ├── curve_widget.clear()          ─── WidgetState → Empty
  └── tracked_symbols.clear()
```

## 5. Dependency Rule Verification

| Rule | Status | Evidence |
|---|---|---|
| Lower-level storage → no higher-level objects | PASS | No reverse ownership |
| Renderer → no RSStore/SessionCache access | PASS | `CurveRenderer` takes `&CurveLayout` only |
| Widget → no SessionCache access | PASS | `CurveWidget` takes `RenderBuffer` only |
| Calculator → no runtime state | PASS | `calculate_rs1m` is a free function |
| SessionCache → no RSStore ownership | PASS | App `RSStore` is separate from domain `RsStore` |
| RSStore → no SessionCache ownership | PASS | No back-reference in `RSStore` |
| Data provider → no mutation | PASS | `RSCurveDataProvider` has only read methods + `set_store()` which replaces the snapshot |
| Screen → no calculation state | PASS | `screen/` module only calls `widget.render()` |

## 6. Test Matrix

| Test | Expected | Actual | Status |
|---|---|---|---|
| Runtime creates session-owned state only at session start | PASS | `start_session()` creates `SessionCache` + `BarAggregator` | PASS |
| Reset removes all session-owned data | PASS | `reset()` sets all to `None`/empty | PASS |
| SessionCache cannot be mutated through query interfaces | PASS | `SessionCacheReader` trait has only `get_bar()`, `get_sample()`, `session_id()` | PASS |
| RSStore is sole owner of stored RS1m samples | PASS | Only `insert_sample()` can add; `clear()` can remove | PASS |
| Renderer has no SessionCache or RSStore dependency | PASS | `CurveRenderer` only imports `CurveLayout` | PASS |
| Widget consumes RenderBuffer only | PASS | `CurveWidget::set_buffer(RenderBuffer)` | PASS |
| Benchmark mappings are owned by runtime coordinator | PASS | `RSRuntimeCoordinator` contains `benchmark_map` | PASS |
| No mutable reference escapes SessionCache or RSStore APIs | PASS | Public methods return `Option<&T>` (immutable borrows) or cloned values | PASS |
| Snapshot values are independent immutable data | PASS | `CurveSnapshot` is a fully owned struct, no borrows | PASS |
| Repeated start/reset does not retain previous-session state | PASS | `reset()` + `start_session()` creates fresh instances | PASS |
