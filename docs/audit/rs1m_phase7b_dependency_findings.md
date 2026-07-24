# RS1m Phase 7.B — Dependency Audit Findings

## Summary

| # | Finding | Classification | Severity | Status |
|---|---------|---------------|----------|--------|
| 1 | No circular dependencies found | — | — | PASS |
| 2 | No reverse dependencies found | — | — | PASS |
| 3 | No forbidden cross-layer access | — | — | PASS |
| 4 | `bar_aggregator` depends on `normalizer` (allowed) | — | — | PASS |
| 5 | `session_cache_ingestion` imports `moo_domain` only | — | — | PASS |
| 6 | `session_cache_query` imports `moo_domain` only | — | — | PASS |
| 7 | `rs_pipeline` imports `session_cache_query` (read-only) | — | — | PASS |
| 8 | `tui_renderer` imports `tui_curve` only | — | — | PASS |
| 9 | `tui::rs_widget` imports `tui_renderer` and `ratatui` | — | — | PASS |
| 10 | `tui::screen` imports `tui::rs_widget` and `ratatui` | — | — | PASS |
| 11 | `app::runtime` imports all lower layers (composition) | — | — | PASS |
| 12 | All lower layers avoid importing `app::runtime` | — | — | PASS |

## Finding 1: No circular dependencies

All 35 audited dependency edges form a directed acyclic graph (DAG). No module depends on itself or on a module that transitively depends on it.

**Status**: PASS

## Finding 2: No reverse dependencies

No lower-layer module imports a higher-layer module. All imports flow downward from Application → Screen → Widget → Renderer → Layout → Data Provider → Store → Pipeline → Query → Domain.

**Status**: PASS

## Finding 3: Forbidden dependency verification

| Forbidden Pattern | Check | Status |
|---|---|---|
| Connection → TUI | Connection imports no TUI | PASS |
| Normalizer → SessionCache | Normalizer has no session deps | PASS |
| Aggregator → RSStore | Aggregator imports domain + normalizer only | PASS |
| SessionCache → RS pipeline | Domain SessionCache is in `moo_domain`; pipeline in main crate | PASS |
| Renderer → RSStore | Renderer imports `tui_curve` only | PASS |
| Widget → RSStore | Widget imports `tui_renderer` + `ratatui` only | PASS |
| Screen → Calculator | Screen imports widget + ratatui only | PASS |
| Lower → App Runtime | No module imports `crate::app` | PASS |

## Forbidden Dependencies: All PASS

## Violations Check

| Rule | Status | Evidence |
|---|---|---|
| No production cycle | PASS | All 35 edges form a DAG |
| No reverse dependency | PASS | All edges flow from higher to lower |
| Renderer → no RSStore | PASS | `tui_renderer` only imports `tui_curve` |
| Renderer → no SessionCache | PASS | No SessionCache import in renderer |
| Widget → no RSStore | PASS | `tui::rs_widget` imports `tui_renderer` + `ratatui` |
| Widget → no SessionCache | PASS | No SessionCache import in widget |
| Screen → no calculator | PASS | Screen imports widget + ratatui only |
| Data provider → read-only | PASS | Provider has only read methods |
| RSStore → no DataProvider | PASS | RSStore has no back-reference |
| SessionCache → no RS Pipeline | PASS | Domain SessionCache in different crate |
| Calculator → no runtime state | PASS | Calculator is zero-field free function |
| Lower → no App Runtime import | PASS | No module imports `crate::app` |
| Public re-exports preserve layers | PASS | All re-exports stay within module boundary |
