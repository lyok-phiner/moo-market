# RS1m Phase 7.A — Ownership Audit Findings

## Findings Summary

| # | Finding | Classification | Severity | Status |
|---|---------|---------------|----------|--------|
| 1 | Domain `RsStore` vs app `RSStore` naming collision but separate ownership | MissingEvidence | Observation | PASS WITH OBSERVATIONS |
| 2 | `CurveWidget` uses `Cell` for interior mutability | HiddenSharedState | Observation | PASS WITH OBSERVATIONS |
| 3 | `BarAggregator` session label derived from `session_id` may mismatch `SessionCache` label | MissingEvidence | Observation | PASS WITH OBSERVATIONS |
| 4 | No explicit `Rc`/`Arc<Mutex<>>` in RS pipeline (intentional single-thread) | MissingEvidence | None | PASS |
| 5 | `RSCurveDataProvider` clones `RSStore` on creation, effectively snapshotting | DuplicateOwner | Low | PASS WITH OBSERVATIONS |
| 6 | `RefreshScheduler` uses `u64` wall-clock millis — no monotonic guarantee | MissingEvidence | Low | PASS WITH OBSERVATIONS |

## Finding 1: Domain vs App RSStore

The domain crate (`moo_domain`) has an internal `RsStore` inside `SessionCache`, while the app crate has its own `RSStore`. These are separate types with separate responsibilities.

- Domain `RsStore`: internal to `SessionCache`, used during `calculate_minute()`.
- App `RSStore`: standalone store owned by `RSPipelineRuntime`, used for TUI querying.

**Verdict**: PASS WITH OBSERVATIONS. The naming is similar but ownership is separate. No cross-layer ownership violation.

## Finding 2: CurveWidget interior mutability

`CurveWidget` uses `Cell<WidgetState>` and `Cell<bool>` for interior mutability via `&self` methods (`mark_resize()`, `clear_resize()`, `state()`). This is safe because:

- `Cell` is `!Sync` so `&CurveWidget` cannot be shared across threads.
- All mutations are single-threaded (TUI event loop).
- The interior state is small (`WidgetState` enum, `bool`).

**Verdict**: PASS WITH OBSERVATIONS. Documented as intentional single-thread pattern.

## Finding 3: Session label consistency

`BarAggregator::new(session_id)` formats a date string `"YYYY-MM-DD"` from the `SessionId`, while `OneMinuteBar` carries a `session_id` field that should match. The `SessionCache::insert_bar()` validates `bar.session_id == session.expected_label()`.

**Verdict**: PASS WITH OBSERVATIONS. The label generation in `BarAggregator` and `SessionId::expected_label()` should use the same format. Currently both use `format!("{:04}-{:02}-{:02}", ...)` which is consistent.

## Finding 4: Single-thread architecture

No `Arc`, `Rc`, `Mutex`, or `RwLock` is used in the RS pipeline components. All state is either:

- Owned unique (e.g., `SessionCache` in `RSPipelineRuntime`)
- Immutable (e.g., `CoordinateMapper`)
- Transient (e.g., `CurveLayout`, `RenderBuffer`)
- Borrowed (e.g., `DaySeriesView`, `SessionCacheReader`)

The only exception is `CallbackDispatcher` which uses `Arc<Mutex<...>>` for thread-safe listener dispatch.

**Verdict**: PASS.

## Finding 5: RSCurveDataProvider clones RSStore

```rust
pub fn update_widget(&mut self) {
    let provider = RSCurveDataProvider::new(self.rs_store.clone());
    ...
    self.data_provider = Some(provider);
}
```

The `RSStore` is cloned each time the widget is updated. This is intentional:

- `RSStore` is a small `HashMap<Symbol, DaySeries<RS1mSample>>`.
- Cloning provides an immutable snapshot for the TUI without borrowing the live store.
- The provider is read-only after construction.

**Verdict**: PASS WITH OBSERVATIONS. The clone cost is bounded (26 symbols × 390 slots).

## Finding 6: RefreshScheduler wall-clock dependency

`RefreshScheduler::should_refresh(now_ms: u64)` requires an external monotonic clock source. The caller (currently test code) must provide the timestamp. No production code reads `std::time::Instant::now()` inside the scheduler.

**Verdict**: PASS WITH OBSERVATIONS. The scheduler is test-only infrastructure; production refresh timing is handled by the TUI event loop.

## Violations Check

| Rule | Status | Evidence |
|------|--------|----------|
| Lower-level storage must not own higher-level runtime objects | PASS | `RSStore` does not own `RSPipelineRuntime` |  
| Renderer must not own or access RSStore | PASS | `CurveRenderer::render()` takes `&CurveLayout` only |  
| Widget must not own or access SessionCache | PASS | `CurveWidget::set_buffer()` takes `RenderBuffer` only |  
| Calculator must not own runtime state | PASS | `Rs1mCalculator` is zero-field |  
| SessionCache must not own RSStore | PASS | `SessionCache` has internal `RsStore`; app `RSStore` is separate |  
| RSStore must not own SessionCache | PASS | No back-reference |  
| Data provider must not mutate RSStore | PASS | `RSCurveDataProvider` is read-only |  
| Screen must not own calculation state | PASS | `screen/` module owns placement only |  

**Overall Verdict**: PASS
