# RS1m Phase 8.H — DataProvider → CurveWidget Wiring

## Data Flow

```text
RSStore
    │ clone (immutable snapshot)
    ▼
RSCurveDataProvider::new(rs_store)
    │ query_full(symbol)
    ▼
CurveSnapshot
    │ CurveLayout::from_snapshot()
    ▼
CurveLayout
    │ CurveRenderer::render()
    ▼
RenderBuffer
    │ CurveWidget::set_buffer()
    ▼
CurveWidget (Ready)
```

## Methods

```rust
RSPipelineRuntime::refresh_widget_for_symbol(symbol, viewport)
RSPipelineRuntime::update_widget()  // first tracked symbol, default viewport
```

## Ownership Chain

RSStore is cloned → DataProvider (read-only) → CurveLayout (transient) → RenderBuffer (transient) → CurveWidget (owned).

## Boundary

| Component | Connected? |
|-----------|-----------|
| DataProvider → CurveWidget | ✅ YES (this phase) |
| Widget → TUI screen | ❌ NO (Phase 8.I) |
| Direct RSStore access | ❌ NO (only via DataProvider) |
