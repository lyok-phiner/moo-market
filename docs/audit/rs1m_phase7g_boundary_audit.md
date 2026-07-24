# RS1m Phase 7.G — Boundary Audit

## Module Boundary Matrix

| Module | Boundary | Allowed Access | Forbidden Access | Violations |
|--------|----------|---------------|------------------|-----------|
| `opend_connection` | Connection lifecycle | `opend`, `transport`, `config` | TUI, domain, RS | 0 |
| `subscription` | Subscription lifecycle | `moo_domain` | OpenD SDK, TUI, RS pipeline | 0 |
| `opend_callback` | Callback adapter | (standalone) | Business logic, RS, SessionCache | 0 |
| `normalizer` | Event normalization | (standalone) | SessionCache, RSStore, TUI | 0 |
| `bar_aggregator` | One-minute bar aggregation | `normalizer`, `moo_domain` | RSStore, SessionCache, TUI | 0 |
| `session_cache_ingestion` | Bar → SessionCache | `moo_domain` | RS pipeline, TUI, RSStore | 0 |
| `session_cache_query` | Read-only cache query | `moo_domain` | Mutation, RS pipeline, TUI | 0 |
| `rs_pipeline` | RS calculation | `moo_domain`, `session_cache_query` | SessionCache mutation, TUI, RSStore | 0 |
| `rs_store` | RS result storage | `moo_domain` | SessionCache, TUI, data provider | 0 |
| `rs_runtime` | RS coordination | `rs_pipeline`, `rs_store`, `session_cache_query` | TUI, SessionCache mutation | 0 |
| `tui_rs_data` | TUI data provider | `rs_store`, `moo_domain` | Renderer, widget, screen internals | 0 |
| `tui_curve` | Curve layout | `tui_rs_data` | RSStore, SessionCache, widget internals | 0 |
| `tui_renderer` | Curve rendering | `tui_curve` | RSStore, SessionCache, data provider | 0 |
| `tui::rs_widget` | Curve widget | `tui_renderer`, `ratatui` | RSStore, SessionCache, rs_pipeline | 0 |
| `tui::screen` | Screen placement | `tui::rs_widget`, `ratatui` | rs_pipeline, RSStore, SessionCache | 0 |
| `app::runtime` | Application orchestration | All lower modules | (top-level, no forbidden) | 0 |

## Cross-Layer Access Audit

| Access Path | From Layer | To Layer | Direction | Allowed? | Evidence |
|------------|-----------|----------|-----------|----------|----------|
| `bar_aggregator` → `normalizer` | 9 (Aggregation) | 9 (Normalizer) | Same | Yes | `use crate::normalizer::*` |
| `bar_aggregator` → `moo_domain` | 9 (Aggregation) | 11 (Domain) | Down | Yes | `use moo_domain::*` |
| `rs_pipeline` → `session_cache_query` | 7 (Pipeline) | 8 (Query) | Down | Yes | `use crate::session_cache_query::*` |
| `rs_runtime` → `rs_pipeline` | 7 (Coordinator) | 7 (Pipeline) | Same | Yes | `use crate::rs_pipeline::*` |
| `rs_runtime` → `rs_store` | 7 (Coordinator) | 6 (Store) | Down | Yes | `use crate::rs_store::*` |
| `tui_rs_data` → `rs_store` | 5 (Data) | 6 (Store) | Up* | Yes (read-only) | `use crate::rs_store::*` |
| `tui_curve` → `tui_rs_data` | 4 (Layout) | 5 (Data) | Up* | Yes (read-only) | `use crate::tui_rs_data::*` |
| `tui_renderer` → `tui_curve` | 3 (Renderer) | 4 (Layout) | Up* | Yes | `use crate::tui_curve::*` |
| `tui::rs_widget` → `tui_renderer` | 2 (Widget) | 3 (Renderer) | Up* | Yes | `use crate::tui_renderer::*` |

*Note: The data/rendering pipeline flows upward from lower-numbered layers (storage) to higher-numbered layers (widget). This is intentional — the rendering direction is bottom-up while ownership direction is top-down.

## Public Interface Audit

| Module | Public Types | Public Functions | Correct Scope? |
|--------|-------------|-----------------|---------------|
| `opend_connection` | `ConnectionManager`, `ConnectionState`, `ConnectionError` | `connect`, `disconnect`, `reconnect`, `state`, `is_connected` | Yes |
| `subscription` | 9 types | `subscribe_request`, `activate`, `cancel`, `enqueue`, `dequeue` | Yes |
| `opend_callback` | 4 types | `register`, `unregister`, `dispatch`, `on_*` | Yes |
| `normalizer` | 3 types | `normalize`, `normalize_security`, `normalize_sub_type` | Yes |
| `bar_aggregator` | 3 types + `MinuteBucket` | `ingest`, `finalize_all`, `active_bucket` | Yes |
| `session_cache_ingestion` | `IngestionOutcome` | `ingest_completed_bar` | Yes |
| `session_cache_query` | 3 types + trait | `get_bar`, `get_sample`, `session_id` | Yes |
| `rs_pipeline` | 3 types | `compute_for_symbol`, `update_minute`, `on_*` | Yes |
| `rs_store` | `RSStore` | `insert_sample`, `get_sample`, `series`, `clear` | Yes |
| `rs_runtime` | 2 types | `on_tracked_bar`, `on_benchmark_bar`, `set_benchmark` | Yes |
| `tui_rs_data` | 3 types | `query`, `query_full`, `has_data`, `symbols` | Yes |
| `tui_curve` | 5 types | `from_snapshot`, `map_y`, `map_x` | Yes |
| `tui_renderer` | 2 types | `render` | Yes |
| `tui::rs_widget` | 2 types | `set_buffer`, `to_lines`, `render`, `clear`, `mark_resize` | Yes |
| `tui::screen` | 2 types | `render_rs_curve_panel` | Yes |
| `app::runtime` | 1 type | `start_session`, `process_market_event`, `reset` | Yes |

## Boundary Violation Check

### Forbidden dependency patterns — all PASS

| Pattern | Check | Verdict |
|---------|-------|---------|
| Connection → TUI | Connection has no TUI imports | PASS |
| Normalizer → SessionCache | Normalizer has no session imports | PASS |
| Aggregator → RSStore | Aggregator imports normalizer + domain only | PASS |
| SessionCache → RS pipeline | Domain SessionCache is in different crate | PASS |
| Renderer → RSStore | Renderer imports tui_curve only | PASS |
| Widget → RSStore | Widget imports tui_renderer + ratatui only | PASS |
| Screen → Calculator | Screen imports widget + ratatui only | PASS |
| Lower layer → Application | No module imports `crate::app` | PASS |
| Storage → Consumer | RSStore has no DataProvider import | PASS |

### Public API exposure — all PASS

| Check | Verdict |
|-------|---------|
| ConnectionManager exposes no internal connection handle | PASS |
| SessionCacheReader exposes no mutation methods | PASS |
| RSStore exposes no internal iterator over raw HashMap | PASS |
| CurveWidget exposes no access to renderer internals | PASS |
| RSCurveDataProvider exposes no direct RSStore reference | PASS |

## Findings

| # | Finding | Status |
|---|---------|--------|
| 1 | All 16 audited modules respect their allowed/forbidden boundaries | PASS |
| 2 | No cross-layer access violations found | PASS |
| 3 | All public APIs are scoped to their module's responsibility | PASS |
| 4 | No boundary violations remain unresolved | PASS |

## Verdict

| Metric | Status |
|--------|--------|
| Modules audited | 16 |
| Boundary violations | 0 |
| Public API scope violations | 0 |
| Cross-layer access violations | 0 |
| Forbidden dependency violations | 0 |
