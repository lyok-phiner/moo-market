# RS1m Phase 6.2 — TUI Curve Layout

```text
CurveSnapshot (data)
        │
        ▼
CurveLayout::from_snapshot(snapshot, viewport)
        │
        ├── CoordinateMapper (value → terminal y, minute → terminal x)
        └── Vec<MappedPoint> { minute_index, x, y, value }
        │
        ▼
Renderer receives layout primitives (no data access)
```

- `CoordinateMapper` handles value-to-y and minute-to-x mapping.
- `CoordinateMapper::new(value_min, value_max)` — range computed from data.
- Single-value series falls back to range = 1.0.
- `CurveLayout` contains all computed data: snapshot, viewport, mapper, points.
- No drawing, terminal backend, RS calculation, or RSStore mutation.
