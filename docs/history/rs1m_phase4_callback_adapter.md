# RS1m Phase 4.3.1 — OpenD Callback Adapter

```text
OpenD SDK callbacks
        │
        ▼
CallbackAdapter
  on_subscription_ack()
  on_push_data()
  on_connection_status()
  on_error()
        │
        ▼
CallbackEvent (typed enum)
        │
        ▼
CallbackDispatcher (thread-safe, Arc<Mutex<>>)
  register() / unregister() / dispatch()
        │
        ▼
CallbackRegistration trait listeners
```

- `CallbackAdapter` is the single entry point for OpenD callback data.
- It converts raw callback data into typed `CallbackEvent` values.
- No normalization (no `OneMinuteBar` conversion), no business logic.
- `CallbackDispatcher` owns registered listeners and dispatches events to all.
- Thread-safe via `Arc<Mutex<HashMap<ListenerId, ListenerEntry>>>`.
- No subscription, SessionCache, Calculator, BenchmarkRegistry, or TUI dependency.
