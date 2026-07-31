# RS1m Phase 4.1 — OpenD Connection Layer

```text
Application
    │
    ▼
ConnectionManager
    │
    ▼
SafeOpenDConnection  (Arc<Mutex<OpenDConnection>>)
    │
    ▼
OpenDConnection  (transport + rate-limiter + requester + init)
    │
    ▼
OpendTransport + OpendRequester
    │
    ▼
OpenD
```

- `ConnectionManager` is the public entry point. It owns a `MooConfig` and a
  thread-safe `SafeOpenDConnection`.
- `OpenDConnection` owns transport, rate-limiter, requester, and init info.
  It contains zero business logic about RS, benchmarks, sessions, or TUI.
- State machine: `Idle → Connecting → Connected → Disconnected → Reconnecting`.
- Reconnect uses capped exponential backoff (1 s → 30 s).
- QuoteContext is represented by the combination of `OpendTransport`,
  `OpendRateLimitManager`, and `OpendRequester` after successful init.
- No subscription, callback, event parsing, or dispatching exists in this layer.
