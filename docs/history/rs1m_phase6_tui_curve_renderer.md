# RS1m Phase 6.3 — TUI Curve Renderer

```text
CurveLayout (mapped points)
        │
        ▼
CurveRenderer::render(layout)
        │
        ├── Draw dots at each mapped (x, y)
        ├── Line interpolation between consecutive points
        └── Produce RenderBuffer { lines, width, height }
        │
        ▼
RenderBuffer (Vec<String> terminal lines)
```

- `CurveRenderer` consumes only `CurveLayout`.
- No direct data access, no RS calculation, no RSStore mutation.
- Line interpolation via linear steps between consecutive points.
- `RenderBuffer` is a plain `Vec<String>` ready for terminal output.
- No user interaction, colors, or terminal backend.
