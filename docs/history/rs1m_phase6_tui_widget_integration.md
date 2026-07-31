# RS1m Phase 6.4 — TUI Widget Integration

```text
RenderBuffer (from CurveRenderer)
        │
        ▼
CurveWidget (under src/tui/rs_widget/)
  set_buffer(buf)
  to_lines() → Vec<Line>
  render() → Paragraph
  clear()
  mark_resize() / clear_resize()
```

- `CurveWidget` wraps `RenderBuffer` for use with ratatui.
- `to_lines()` converts buffer rows into ratatui `Line` values.
- `render()` produces a ratatui `Paragraph` widget with a bordered block.
- Widget lifecycle: `Empty → Ready → NeedsResize → Ready`.
- Widget consumes only `RenderBuffer` — no data access.
- Placed under `src/tui/` to satisfy terminal crate governance rules.
