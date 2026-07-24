# RS1m Phase 7.B — Dependency Audit

## 1. Audit Method

The audit was performed by:

1. Scanning every `use` statement in every RS1m production module.
2. Classifying each import by direction (higher-to-lower, lower-to-higher, same-layer).
3. Verifying that no lower layer imports application runtime.
4. Checking that renderer, widget, and screen layers do not access storage or calculation layers.
5. Auditing public re-exports for layer-boundary violations.
6. Running automated source-scanning checks.
7. Cross-referencing with Cargo.toml for external dependencies.

No production behavior or APIs were changed.

## 2. Layer Model

```
Layer 0 (Top):  Application Runtime       (app::runtime)
Layer 1:        Screen Integration         (tui::screen)
Layer 2:        Widget Layer               (tui::rs_widget)
Layer 3:        Renderer Layer             (tui_renderer)
Layer 4:        Curve Layout               (tui_curve)
Layer 5:        Data Provider              (tui_rs_data)
Layer 6:        RS Store                   (rs_store)
Layer 7:        RS Pipeline                (rs_pipeline, rs_runtime)
Layer 8:        Ingestion / Query          (session_cache_ingestion, session_cache_query)
Layer 9:        Aggregation / Normalizer   (bar_aggregator, normalizer)
Layer 10:       Callback / Connection      (opend_callback, opend_connection, subscription)
Layer 11 (Base): Domain Contracts          (moo_domain, moo_security, etc.)
```

Each layer may import only from its own layer or lower layers.

## 3. Module Inventory

| Module | Layer | Production Imports | Test Imports |
|--------|-------|-------------------|--------------|
| `opend_connection` | 10 | `transport`, `opend`, `config` | `MooConfig` |
| `subscription` | 10 | `moo_domain` | `Market`, `Security` |
| `opend_callback` | 10 | (standalone) | (std only) |
| `normalizer` | 9 | (standalone) | `SystemTime` |
| `bar_aggregator` | 9 | `normalizer`, `moo_domain` | `normalizer` |
| `session_cache_ingestion` | 8 | `moo_domain` | `moo_domain` |
| `session_cache_query` | 8 | `moo_domain` | `moo_domain` |
| `rs_pipeline` | 7 | `moo_domain`, `session_cache_query` | `rs_store` (test) |
| `rs_store` | 6 | `moo_domain` | `moo_domain` |
| `rs_runtime` | 7 | `rs_pipeline`, `rs_store`, `session_cache_query` | `moo_domain` |
| `tui_rs_data` | 5 | `rs_store`, `moo_domain` | `rs_store` |
| `tui_curve` | 4 | `tui_rs_data` | `rs_store` (test) |
| `tui_renderer` | 3 | `tui_curve` | `rs_store` (test), `tui_curve`, `tui_rs_data` |
| `tui::rs_widget` | 2 | `tui_renderer`, `ratatui` | (std only) |
| `tui::screen` | 1 | `tui::rs_widget`, `ratatui` | (std only) |
| `app::runtime` | 0 | All lower layers | `moo_domain` |

## 4. Forbidden Dependency Rules — All PASS

| Rule | Status |
|---|---|
| No production dependency cycle | PASS |
| No reverse dependency | PASS |
| Renderer has no RSStore dependency | PASS |
| Renderer has no SessionCache dependency | PASS |
| Widget has no RSStore dependency | PASS |
| Widget has no SessionCache dependency | PASS |
| Screen has no calculator dependency | PASS |
| Data provider uses RSStore read-only | PASS |
| RSStore has no DataProvider dependency | PASS |
| SessionCache has no RS pipeline dependency | PASS |
| Calculator has no runtime-state dependency | PASS |
| Lower-level modules have no app/runtime import | PASS |

## 5. Test-Only Dependencies

The following production modules import `rs_store` only in their test modules:

- `tui_renderer` — test helper `snapshot_with_values()` creates a store.
- `tui_curve` — test helper creates a store for layout tests.
- `rs_pipeline` — test helper creates a store for pipeline tests.

These test-only imports are acceptable because:
- The production code path has no RSStore dependency.
- The test modules are compiled only during `cargo test`.
- No test dependency leaks into production builds.
