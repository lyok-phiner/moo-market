# RS1m Phase 4.2.1 — Subscription Contracts & State Model

```text
Application
    │
    ▼
SubscriptionRegistry (state + handles)
    │
    ▼
SubscriptionState (Idle → Pending → Active → Unsubscribing → Released)
                                      ↘ Pending → Failed
```

- `SubscriptionState` defines the lifecycle with explicit transition rules.
- `SubscriptionRequest` carries a unique `SubscriptionId` and the target `Security`.
- `SubscriptionRegistry` owns all handle state. It maps `Security → (state, id)`.
- No OpenD SDK calls, callback registration, reconnect logic, SessionCache, or
  Calculator dependency.
- `SubscriptionRegistry` compiles independently of any infrastructure crate.
