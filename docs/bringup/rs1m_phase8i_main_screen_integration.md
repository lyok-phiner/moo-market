# RS1m Phase 8.I — MainScreen Integration & End-to-End Demo

## Integrated Pipeline

```text
Application (App → TUI main loop)
    │
    ├── App::rs_runtime (RSPipelineRuntime)
    │   └── curve_widget(): CurveWidget
    │
    └── TUI render loop (every frame)
        └── render_loaded_content()
            └── render_rs_curve_panel(frame, widget, config, rect)
                └── CurveWidget::render() → ratatui Paragraph
```

## Render Integration

The RS curve panel is rendered inside `render_loaded_content()` when the widget has data. It occupies up to 10 lines at the bottom of the main content area.

```text
┌─────────────────────────────────────┐
│ Breadth  │ Top30 / Watchlist       │
│          │                          │
│ ETF      │                          │
│          │                          │
├──────────┤                          │
│ RS1m     │                          │
│ Curve    │                          │
└──────────┴──────────────────────────┘
│ Detail Panel (if expanded)          │
└─────────────────────────────────────┘
```

## End-to-End Data Flow

```text
Market Data (simulated or live)
    ↓ EventNormalizer
    → NormalizedMarketEvent
    ↓ BarAggregator
    → OneMinuteBar (on rollover)
    ↓ SessionCache
    → DaySeries storage
    ↓ IncrementalRSUpdatePipeline
    → RS1mSample
    ↓ RSStore
    ↓ RSCurveDataProvider (snapshot)
    ↓ CurveLayout → CurveRenderer → RenderBuffer
    ↓ CurveWidget::set_buffer()
    ↓ TUI render → Screen displayed
```

## Full Pipeline Verification

| Stage | Method | Module |
|-------|--------|--------|
| Create runtime | `RSPipelineRuntime::new()` | `app::runtime` |
| Start session | `start_session(sid)` | `app::runtime` |
| Process market event | `process_market_event()` | `app::runtime` |
| Aggregate | `aggregate_normalized_event()` | `app::runtime` |
| Store bars | `ingest_bar_to_session_cache()` | `app::runtime` |
| Compute RS | `compute_rs_for_minute()` | `app::runtime` |
| Store RS | `store_rs_sample()` | `app::runtime` |
| Query data | `query_full_curve()` | `app::runtime` |
| Refresh widget | `update_widget()` | `app::runtime` |
| Render | `render_rs_curve_panel()` | `tui::screen` |
