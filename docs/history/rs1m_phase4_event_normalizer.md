# RS1m Phase 4.3.2 — Callback Event Normalizer

```text
CallbackEvent (raw)
        │
        ▼
EventNormalizer
  normalize(security, sub_type, payload_data)
        │
        ▼
Result<NormalizedMarketEvent, NormalizerError>
```

- `EventNormalizer` is a pure stateless normalizer.
- Input: raw security string, sub_type string, binary payload data.
- Output: validated `NormalizedMarketEvent` with canonical security, sub_type,
  timestamp_ms, and typed `NormalizedPayload`.
- Validation: security trimmed/uppercase (≤20 chars), sub_type restricted to
  known types (`basicquote`, `kline`, `ticker`, `orderbook`, `timeline`).
- Payload parsing: minimal key=value parsing for demonstration; real
  implementations decode protobuf/JSON per sub_type.
- No SessionCache, Calculator, BenchmarkRegistry, subscription, or TUI
  dependency.
