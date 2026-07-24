# RS1m Phase 7.B — Dependency Graph

```text
app::runtime (Application)
  │
  ├──► bar_aggregator (Aggregation)
  │     └──► normalizer (Normalization)
  │           └──► (standalone, no RS deps)
  │     └──► moo_domain
  │
  ├──► normalizer
  │
  ├──► session_cache_ingestion
  │     └──► moo_domain
  │
  ├──► rs_pipeline (RS Calculation)
  │     ├──► session_cache_query (Read-only)
  │     │     └──► moo_domain
  │     └──► moo_domain
  │
  ├──► rs_store (RS Result Storage)
  │     └──► moo_domain
  │
  ├──► rs_runtime (RS Coordinator)
  │     ├──► rs_pipeline
  │     ├──► rs_store
  │     └──► session_cache_query
  │
  ├──► tui_rs_data (Data Provider)
  │     ├──► rs_store
  │     └──► moo_domain
  │
  ├──► tui_curve (Curve Layout)
  │     └──► tui_rs_data
  │
  ├──► tui_renderer (Curve Renderer)
  │     └──► tui_curve
  │
  ├──► tui::rs_widget (Curve Widget)
  │     └──► tui_renderer
  │     └──► ratatui (external)
  │
  ├──► tui::screen (Screen)
  │     └──► tui::rs_widget
  │     └──► ratatui (external)
  │
  └──► moo_domain (Domain)
        └──► serde (external)
```

## Dependency flow summary

```
Application → Screen → Widget → Renderer → Layout → DataProvider → Store → Pipeline → Query → Domain
                                                                                  │
                                                                           (also: rs_runtime)
                                                                                  │
                                                                           Aggregator → Normalizer → Domain
```

All arrows point downward. No reverse dependencies exist.
