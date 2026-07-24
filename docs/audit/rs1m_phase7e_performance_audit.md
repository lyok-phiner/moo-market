# RS1m Phase 7.E — Performance Audit

## Complexity Matrix

| Operation | Module | Complexity | Input Size | Frequency | Amortized |
|-----------|--------|-----------|------------|-----------|-----------|
| Connection init | `opend_connection` | O(1) | 1 connection | Session start | O(1) |
| Subscribe request | `subscription` | O(S) hash | S = active subs | Symbol add | O(1) avg |
| Event normalization | `normalizer` | O(P) parse | P = payload size | Per event | O(P) |
| Bar ingest (same minute) | `bar_aggregator` | O(1) hash | 1 bucket | Per event | O(1) |
| Bar rollover | `bar_aggregator` | O(1) clone | 1 bucket | Per minute change | O(1) |
| Bar finalize all | `bar_aggregator` | O(S) | S = symbols | Session end | O(S) |
| SessionCache insert | `session_cache` | O(1) hash + O(1) slot | 1 bar | Per completed bar | O(1) |
| SessionCache query | `session_cache` | O(1) hash + O(1) slot | 1 query | Per calculation | O(1) |
| RS calculate minute | `rs_pipeline` | O(1) | 2 bars | Per aligned minute | O(1) |
| RS full session scan | `rs_pipeline` | O(M × P) | M=390, P=#pairs | Request | O(390 × P) |
| RSStore insert | `rs_store` | O(1) hash | 1 sample | Per calculation | O(1) |
| RSStore query | `rs_store` | O(1) hash + O(1) slot | 1 query | Per TUI render | O(1) |
| RSStore full scan | `rs_store` | O(S × 390) | S = symbols | Session end | O(S × 390) |
| Curve query (range) | `tui_rs_data` | O(R) | R = range size (≤390) | Per TUI render | O(R) |
| Curve layout build | `tui_curve` | O(R) | R = range size | Per TUI render | O(R) |
| Curve render | `tui_renderer` | O(P + L) | P = points, L = line steps | Per TUI render | O(P + L) |
| Widget set buffer | `tui::rs_widget` | O(1) pointer | 1 buffer | Per completed bar | O(1) |
| Widget to_lines | `tui::rs_widget` | O(H) clone | H = height (≤390) | Per TUI render | O(H) |
| Full pipeline per event | `app::runtime` | O(1) + O(T) | T = tracked symbols | Per completed bar | O(T) |
| Session reset | `app::runtime` | O(1) drop | — | Session end | O(1) |

**Worst-case analysis**: Full session recompute (390 minutes × 26 symbols × 1 benchmark) = 390 × 26 = 10,140 calculations.

## Allocation Audit

| Allocation Site | Module | Size | Frequency | Persists? | Notes |
|----------------|--------|------|-----------|-----------|-------|
| `DaySeries::new()` | `moo_domain` | 390 × Option<T> | Per symbol per session | Session | Fixed 390 slots |
| `SubscriptionRequest` | `subscription` | 1 request | Per subscribe | Subscription | Freed on cancel |
| `CallbackEvent::PushData` | `callback` | Event + data | Per push | Transient | Freed after dispatch |
| `NormalizedMarketEvent` | `normalizer` | Event struct | Per event | Transient | Freed after ingest |
| `MinuteBucket` | `bar_aggregator` | 1 bucket | Per symbol-minute | Minute | Freed on rollover |
| `OneMinuteBar` | `bar_aggregator` | 1 bar | Per rollover | Transient | Freed after ingestion |
| `RS1mSample` | `rs_pipeline` | 1 sample | Per calculation | Session | In day series (390 per symbol) |
| `CurveSnapshot` | `tui_rs_data` | 390 × Option | Per TUI render | Transient | Freed after layout |
| `CurveLayout` | `tui_curve` | Layout struct + points | Per TUI render | Transient | Freed after render |
| `RenderBuffer` | `tui_renderer` | W×H chars | Per TUI render | Transient | Freed after widget update |
| `RSStore` clone | `app::runtime` | All samples | Per bar update | Transient | Freed after provider creation |

**Notable**: `RSStore` is cloned on every widget update. With 26 symbols × 390 samples = ~10,140 `RS1mSample` values, each containing strings and f64 values. At ~100 bytes per sample, this is ~1 MB per clone. This occurs approximately once per second (per completed bar).

## Clone Audit

| Clone Site | Type | Reason | Impact |
|-----------|------|--------|--------|
| `RSStore::clone()` | `RSStore` | Snapshot for data provider | ~1 MB per clone |
| `MinuteBucket::clone()` | `MinuteBucket` | Rollover produces owned bar | 1 struct per minute |
| `RS1mSample` | `RS1mSample` | Store insert copies sample | 1 per calculation |
| `Vec<String>` in RenderBuffer | `Vec<String>` | to_lines() clones each line | W × H chars per frame |
| `DaySeries::insert()` value | Generic T | Insert copies value | 1 per insert |

## Hot Path Analysis

### Hot Path 1: Market Event → Normalized Bar

```text
Path length: 3 function calls
Complexity: O(1) hash + O(P) parse
Allocations: NormalizedMarketEvent (transient)
Frequency: Up to 10+ events/second during active market
```

### Hot Path 2: Completed Bar → RS1mSample

```text
Path length: 5 function calls
Complexity: O(1) per tracked symbol
Allocations: RS1mSample (one per tracked symbol)
Frequency: Once per minute per tracked-benchmark pair
```

### Hot Path 3: TUI Frame Render

```text
Path length: 4 function calls
Complexity: O(R) range scan + O(P) point render
Allocations: CurveSnapshot + CurveLayout + RenderBuffer
Frequency: TUI refresh rate (every 100ms)
```

## Performance Findings

### Finding 1: RSStore clone on widget update (Observation)

The `RSPipelineRuntime::update_widget()` clones the entire `RSStore` on every completed bar to create an immutable snapshot for the data provider.

- **Impact**: ~1 MB allocation per second during active market
- **Mitigation if needed**: Use an `Arc<RSStore>` with copy-on-write, or a generation-counter-based snapshot
- **Current verdict**: Acceptable for typical session sizes (≤26 symbols)

### Finding 2: RenderBuffer string allocation (Observation)

`CurveWidget::to_lines()` clones each `String` line from the `RenderBuffer`. For a standard 80×20 terminal, this is 20 strings of 80 chars = 1.6 KB per frame.

- **Impact**: 1.6 KB × 10 FPS = 16 KB/sec
- **Verdict**: Negligible

### Finding 3: Full session scan O(S × 390) (Observation)

Full RS pipeline computation scans all 390 minutes for each tracked symbol. With 26 symbols, this is 10,140 calculations.

- **Impact**: ~10K calculations per session start
- **Verdict**: Acceptable (one-time cost per session)

### Finding 4: DaySeries 390-slot pre-allocation (Observation)

Each `DaySeries` pre-allocates a `Vec<Option<T>>` with 390 slots. With 26 symbols and 2 stores (bars + RS), this is 26 × 390 × 2 = ~20,280 slots.

- **Impact**: ~20K × 16 bytes = ~325 KB per session
- **Verdict**: Negligible

## Verdict

| Metric | Status |
|--------|--------|
| No O(N²) algorithms | PASS |
| No unexpected allocations | PASS |
| Clone costs documented | PASS |
| Hot paths identified | PASS |
| Performance findings documented | PASS |
