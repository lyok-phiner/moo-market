# RS1m Phase 4.2.2 — Subscription Request Lifecycle

```text
Application
    │ submit(request)
    ▼
SubscriptionRequestQueue (FIFO)
    │ dequeue()
    ▼
SubscriptionExecutor (trait)
    │ execute(request)
    ▼
SubscriptionRegistry (state update)
    │ activate() / cancel()
    ▼
Pending → Active / Failed
```

- `SubscriptionRequestQueue` provides FIFO ordering, duplicate suppression, and
  cancel-by-security.
- `SubscriptionExecutor` is a trait implemented by the infrastructure layer for
  actual OpenD subscribe/unsubscribe protocol calls.
- `NoopSubscriptionExecutor` exists for testing.
- `SubscriptionRegistry` is the state owner updated after execution.
- No OpenD SDK calls, callback registration, reconnect logic, SessionCache, or
  Calculator dependency.
