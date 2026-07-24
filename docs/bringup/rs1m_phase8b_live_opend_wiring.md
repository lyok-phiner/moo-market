# RS1m Phase 8.B — Live OpenD Wiring

## Ownership Path

```text
Application (App struct)
    owns
OpenDLifecycle (App::opend field)
    owns
    ├── ConnectionManager (Option)
    ├── CallbackAdapter (Option)
    ├── EventNormalizer (value)
    ├── DiagnosticSink (bounded ring buffer)
    └── connected (AtomicBool)
```

## Startup Path

```text
App::new()
    → opend: OpenDLifecycle::new()
    → Inactive (not connected)

App::opend_init(config)
    → OpenDLifecycle::init(config)
    → ConnectionManager created
    → CallbackAdapter created
    → Ready to connect
```

## Shutdown/Reset Path

```text
App::opend_shutdown()
    → OpenDLifecycle::shutdown()
    → connection = None
    → adapter = None
    → sink cleared
    → connected = false
```

## Callback Registration Lifetime

The callback adapter is created during `init()` and destroyed during `shutdown()`.
Registration is explicit and scoped to the adapter's lifetime.

## Callback Threading Model

- OpenD callbacks arrive on the connection's async context.
- The `CallbackAdapter` dispatches synchronously to registered listeners.
- The `EventNormalizer` is called synchronously from the callback handler.
- The `DiagnosticSink` captures normalized events in a bounded ring buffer.
- No blocking TUI or RS work is performed inside the callback path.

## Raw-to-Normalized Transformation Map

| Raw Field | Normalized Field | Normalizer Step |
|-----------|-----------------|-----------------|
| `security` string | `NormalizedMarketEvent.security` | `normalize_security()` → uppercase, trim |
| `sub_type` string | `NormalizedMarketEvent.sub_type` | `normalize_sub_type()` → lowercase, validate |
| payload bytes | `NormalizedMarketEvent.payload` | Payload parsing |
| event timestamp | `NormalizedMarketEvent.timestamp_ms` | `SystemTime::now()` |

## Bounded Sink Design

- Capacity: 1024 events
- Drop behavior: oldest event removed when full
- `dropped` counter tracks lost events
- Disabled by default; enable via `sink.enable()`
- Owned by `OpenDLifecycle`

## Integration Confirmation

- Aggregator integrated: NO
- RS pipeline integrated: NO
- RSStore integrated: NO
- TUI integrated: NO
