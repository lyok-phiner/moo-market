# RS1m Phase 8.G — RSStore → DataProvider Wiring

## Data Flow

```text
RSStore (sole owner of RS history)
    │ clone (immutable snapshot)
    ▼
RSCurveDataProvider::new(rs_store)
    │ read-only queries
    ├── query(symbol, range) → CurveSnapshot
    └── query_full(symbol) → CurveSnapshot
```

## Methods

```rust
RSPipelineRuntime::create_data_provider() -> RSCurveDataProvider
RSPipelineRuntime::query_curve(symbol, range) -> CurveSnapshot
RSPipelineRuntime::query_full_curve(symbol) -> CurveSnapshot
```

## Ownership Chain

RSStore is cloned to create an immutable snapshot for the provider. The provider is read-only and cannot mutate RSStore.

## Boundary

| Component | Connected? |
|-----------|-----------|
| RSStore → DataProvider | ✅ YES (this phase) |
| DataProvider → CurveWidget | ❌ NO |
| DataProvider → TUI | ❌ NO |
