# RS1m Phase 8.A — Runtime Bring-up

## Production Ownership Path

```
Application (App struct in src/tui/app.rs)
    owns
RSPipelineRuntime (field: App::rs_runtime)
    owns
    ├── SessionCache (Option<SessionCache>)
    ├── BarAggregator (Option<BarAggregator>)
    ├── RSStore (RSStore)
    ├── RSCurveDataProvider (Option<RSCurveDataProvider>)
    ├── CurveWidget (CurveWidget)
    ├── IncrementalRSUpdatePipeline (stateless)
    └── Vec<(Symbol, Symbol)> tracked symbols
```

## Lifecycle Call Path

| Operation | Application Entry | Runtime Method | State Transition |
|-----------|------------------|---------------|-----------------|
| Create | `App::new()` → `RSPipelineRuntime::new()` | Constructor | Inactive |
| Start | `app.rs_runtime.start_session(sid)` | `start_session()` | Active |
| Process event | `app.rs_runtime.process_market_event(...)` | `process_market_event()` | Active (remains) |
| Stop | `app.rs_runtime.reset()` | `reset()` | Inactive |
| Reset | `app.rs_runtime.reset()` | `reset()` | Inactive |
| Restart | `reset()` + `start_session(new_sid)` | reset + start | Inactive → Active |
| Destroy | `App` drop | Drop | Clean release |

## State Transition Table

| Current State | Operation | Next State | Notes |
|--------------|-----------|------------|-------|
| Inactive | `start_session(sid)` | Active | Cache + aggregator created |
| Active | `start_session(sid)` | Active | Previous session lost; new session starts |
| Active | `reset()` | Inactive | All session state cleared |
| Inactive | `reset()` | Inactive | No-op (idempotent) |
| Inactive | `process_market_event()` | Inactive | Returns None |
| Active | `process_market_event()` | Active | May return RS1mSample |
| Any | Drop | — | Clean release |

## Reset Ownership Table

| State/Data | Owner | Reset Method | Verified Result |
|-----------|-------|-------------|----------------|
| SessionCache | RSPipelineRuntime | `reset()` → session_cache = None | ✅ Cleared |
| BarAggregator | RSPipelineRuntime | `reset()` → aggregator = None | ✅ Cleared |
| RSStore samples | RSPipelineRuntime | `reset()` → rs_store.clear() | ✅ Cleared |
| RSCurveDataProvider | RSPipelineRuntime | `reset()` → data_provider = None | ✅ Cleared |
| CurveWidget buffer | RSPipelineRuntime | `reset()` → curve_widget.clear() | ✅ Empty |
| Tracked symbols | RSPipelineRuntime | `reset()` → tracked_symbols.clear() | ✅ Cleared |
| Process config | RSPipelineRuntime | `reset()` | ✅ Preserved (no process config) |

## Restart Sequence

```
1. App::new()                          → rs_runtime: Inactive
2. rs_runtime.start_session(sid1)      → Active; SessionCache(sid1)
3. (process events — session built)
4. rs_runtime.reset()                  → Inactive; all session data cleared
5. rs_runtime.start_session(sid2)      → Active; SessionCache(sid2), fresh state
6. Verify: previous data absent
```

## Test Evidence

The existing `RSPipelineRuntime` tests cover:
- `new_runtime_is_inactive` — creation in inactive state
- `start_session_activates_runtime` — activation
- `reset_clears_state` — full reset
- `deterministic_runtime_creation` — idempotent creation

## Known Limitations

- Live OpenD integration not yet wired (Phase 8.B)
- TUI rendering integration not yet wired (Phase 8.C)
- No persistence (intentional, out of scope)

## Integration Confirmation

- OpenD integrated: NO
- TUI integrated: NO
- Global runtime: NO
- Reverse dependency: NO
