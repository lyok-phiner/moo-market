# RS1m Phase 7.1 — End-to-End Runtime Integration

```text
Market data event
        │
        ▼
RSPipelineRuntime::process_market_event(security, sub_type, payload)
        │
        ├── 1. EventNormalizer::normalize() → NormalizedMarketEvent
        ├── 2. BarAggregator::ingest() → optional RolloverOutcome
        ├── 3. ingest_completed_bar() → SessionCache
        ├── 4. IncrementalRSUpdatePipeline::update_minute() → RS1mSample
        ├── 5. RSStore::insert_sample() → store result
        └── 6. update_widget() → CurveWidget → CurveRenderer → RenderBuffer
        │
        ▼
TUI rendering pipeline
```

- `RSPipelineRuntime` is the single runtime entry point for the full RS pipeline.
- Manages session lifecycle: `start_session()`, `reset()`.
- Manages tracked symbols and their benchmarks.
- Wires together: normalizer → aggregator → session cache → RS pipeline → RS store → widget.
- No algorithm changes, no widget/renderer internals modified.
