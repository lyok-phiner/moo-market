# RS1m Phase 7.F — Memory Ownership Audit

## Synchronization Primitives Usage

| Type | Module | Primitive | Reason | Boundary | Thread-safe? |
|------|--------|-----------|--------|----------|-------------|
| `SafeOpenDConnection` | `opend_connection` | `Arc<Mutex<OpenDConnection>>` | Share connection across async tasks | Connection | Yes |
| `CallbackDispatcher` | `opend_callback` | `Arc<Mutex<HashMap>>` | Thread-safe listener dispatch | Callback | Yes |
| `TestEventRecorder` | `subscription::test_helpers` | `Arc<Mutex<Vec>>` | Share recorder between test components | Test only | Yes |
| `CurveWidget::state` | `tui::rs_widget` | `Cell<WidgetState>` | Interior mutability for `&self` methods | Widget | No (!Sync) |
| `CurveWidget::pending_resize` | `tui::rs_widget` | `Cell<bool>` | Interior mutability for `&self` methods | Widget | No (!Sync) |

**Finding**: `Arc<Mutex<>>` usage is justified and contained to connection and callback layers where thread safety is required. `Cell` usage in `CurveWidget` is safe because `CurveWidget` is not `Sync` and is confined to the single-threaded TUI event loop.

## Clone Behavior

### Production clone sites

| Clone Site | Type | Size | Frequency | Justification |
|-----------|------|------|-----------|---------------|
| `RSStore::clone()` | `RSStore` | ~1 MB (26×390 samples) | Per completed bar | Snapshot for data provider (immutable TUI read) |
| `MinuteBucket::clone()` | `MinuteBucket` | ~200 bytes | Per minute rollover | Produce owned `OneMinuteBar` for ingestion |
| `OneMinuteBar` | `OneMinuteBar` | ~200 bytes | Per rollover | Moved into SessionCache |
| `RS1mSample` | `RS1mSample` | ~200 bytes | Per calculation | Copied into DaySeries storage |
| `SubscriptionRequest` | `subscription` | ~100 bytes | Per subscribe | Copied into queue and registry |
| `CallbackEvent` | `opend_callback` | ~200 bytes + payload | Per callback | Dispatched to all listeners |
| `NormalizedMarketEvent` | `normalizer` | ~200 bytes | Per event | Passed to aggregator |
| `CurveSnapshot` | `tui_rs_data` | ~50 KB | Per TUI render | Produced by data provider query |
| `CurveLayout` | `tui_curve` | ~20 KB | Per TUI render | Produced by layout builder |
| `RenderBuffer` | `tui_renderer` | ~2 KB | Per TUI render | Produced by renderer, consumed by widget |

### Clone cost ranking (production hot path)

| Rank | Clone | Bytes | Frequency | Total/sec |
|------|-------|-------|-----------|-----------|
| 1 | RSStore::clone | ~1,000,000 | ~1/sec | ~1 MB/sec |
| 2 | CurveSnapshot | ~50,000 | ~10/sec | ~500 KB/sec |
| 3 | CurveLayout | ~20,000 | ~10/sec | ~200 KB/sec |
| 4 | RS1mSample | ~200 | ~1/sec per symbol | ~5 KB/sec |
| 5 | RenderBuffer | ~2,000 | ~10/sec | ~20 KB/sec |

## Borrow vs Ownership

| Pattern | Example | Direction | Lifetime |
|---------|---------|-----------|----------|
| `&SessionCache` read | `rs_pipeline::pipeline.rs` | Reader borrows from owner | Function scope |
| `&mut RSStore` | `app::runtime::pipeline.rs` | Runtime mutates store | Function scope |
| `&CurveLayout` | `tui_renderer::renderer.rs` | Renderer borrows read-only | Render scope |
| `OneMinuteBar` move | `ingest_completed_bar()` | Owned value moved into cache | Session |
| `RS1mSample` clone | `RSStore::insert_sample()` | Value cloned into DaySeries | Session |
| `RenderBuffer` move | `CurveWidget::set_buffer()` | Owned value moved into widget | Until next set_buffer |

**Finding**: All borrows are scoped to function calls. No reference escapes its owning scope. All persistent storage is done through owned values (clone + move).

## Allocation Ownership

| Allocation | Owner | Lifetime | Freed By |
|-----------|-------|----------|----------|
| `DaySeries<OneMinuteBar>` (390 slots) | `BarStore` within `SessionCache` | Session | `SessionCache` drop |
| `DaySeries<RS1mSample>` (390 slots) | `RsStore` within `SessionCache` (domain) | Session | `SessionCache` drop |
| `DaySeries<RS1mSample>` (390 slots) | `RSStore` (app) | Session | `RSStore::clear()` or drop |
| `HashMap<Symbol, DaySeries<..>>` | `BarStore` / `RSStore` | Session | Store drop |
| `Vec<Option<T>>` (390 slots) | `DaySeries` | Session | `DaySeries` drop |
| `NormalizedMarketEvent` | Call stack | Event processing | Scope exit |
| `RolloverOutcome` | Call stack | Event processing | Scope exit |
| `CurveSnapshot` | Call stack | TUI render | Scope exit |
| `CurveLayout` | Call stack | TUI render | Scope exit |
| `RenderBuffer` | Widget | Widget update | Next `set_buffer()` or `clear()` |
| `Vec<String>` lines | `RenderBuffer` | Widget update | `RenderBuffer` drop |

**Finding**: All long-lived allocations are owned by session-level containers. Transient allocations are stack-owned and freed at scope exit. No allocation leaks.

## Escape Analysis

| Value | Escapes Owner? | To Where? | Mechanism |
|-------|---------------|-----------|-----------|
| `OneMinuteBar` | Yes (from Aggregator) | SessionCache | Ownership move via `ingest_completed_bar()` |
| `RS1mSample` | Yes (from pipeline) | RSStore | Cloned via `insert_sample()` |
| `RSStore` snapshot | Yes | TUI data provider | `clone()` → `RSCurveDataProvider::new()` |
| `RenderBuffer` | Yes (from renderer) | CurveWidget | Ownership move via `set_buffer()` |
| `SessionCache` reference | No | RS pipeline | Borrowed `&SessionCacheReader` |
| `RSStore` reference | No | Data provider | Borrowed via `get_sample()` (returns `Option<&RS1mSample>`) |

**Finding**: Values that escape their producer do so through explicit ownership transfer (move) or controlled cloning. No mutable references escape storage boundaries. No dangling references.

## Interior Mutability Audit

| Type | Cell Type | Field | Access Pattern | Safety |
|------|-----------|-------|---------------|--------|
| `CurveWidget` | `Cell<WidgetState>` | `state` | `&self` get/set via `Cell` | Safe (!Sync, single-thread TUI) |
| `CurveWidget` | `Cell<bool>` | `pending_resize` | `&self` get/set via `Cell` | Safe (!Sync, single-thread TUI) |
| `RecordingSubscriptionExecutor` | `RefCell<usize>` | `index` | `&self` mutation via `RefCell` | Test only |
| `FakeSubscriptionExecutor` | `RefCell<u32>` | `attempts` | `&self` mutation via `RefCell` | Test only |

**Finding**: Production interior mutability is limited to `Cell` in `CurveWidget`, which is safe due to single-thread TUI confinement. All `RefCell` usage is test-only.

## Memory Lifetime Matrix

| Object | Created | Lifetime | Destroyed | Max Age |
|--------|---------|----------|-----------|---------|
| `ConnectionManager` | App start | Process | App exit | Process lifetime |
| `SubscriptionRegistry` | App start | Process | App exit | Process lifetime |
| `CallbackDispatcher` | App start | Process | App exit | Process lifetime |
| `SessionCache` | `start_session()` | Session | `reset()` or new `start_session()` | Trading day |
| `BarAggregator` | `start_session()` | Session | `reset()` | Trading day |
| `RSStore` | App start | Process (data: session) | `clear()` | Session |
| `DaySeries` slots | Session start | Session | Store drop | Trading day |
| `MinuteBucket` | First event for minute | Minute | Rollover | ~60 seconds |
| `CurveWidget` buffer | `set_buffer()` | Until next buffer | `set_buffer()` or `clear()` | ~100ms |
| `RenderBuffer` | `render()` | Frame | Next frame | ~100ms |
| `NormalizedMarketEvent` | `normalize()` | Event path | Scope exit | <1ms |
| `RS1mSample` | `calculate_rs1m()` | Session | `clear()` | Trading day |

## Verdict

| Category | Status | Findings |
|----------|--------|----------|
| Clone behavior | PASS | All clones documented and justified |
| Borrow vs ownership | PASS | No reference escapes scope |
| Arc/Mutex usage | PASS | Justified for connection and callback thread safety |
| Cell/RefCell usage | PASS | `Cell` in widget (safe, single-thread); `RefCell` test-only |
| Allocation ownership | PASS | All allocations have clear owners |
| Escape analysis | PASS | Escaped values use explicit move or controlled clone |
| Memory lifetime | PASS | All lifetimes match their use case |
