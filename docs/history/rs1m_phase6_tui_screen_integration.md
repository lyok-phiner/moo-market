# RS1m Phase 6.5 — TUI Screen Integration

```text
App state
    │
    ▼
render function → render_rs_curve_panel(frame, widget, config, area)
    │
    ├── if !config.visible || area too small → skip
    ├── if !widget.has_data() → render "awaiting data..." placeholder
    └── else → widget.render() → ratatui Paragraph
    │
    ▼
Terminal output
```

- `RSCurvePanelConfig`: visibility toggle, width/height ratio hints.
- `RefreshScheduler`: time-based refresh trigger helper.
- Screen integration owns widget placement only; widget internals are unchanged.
- No rendering algorithm changes, no RS pipeline changes, no data provider changes.
