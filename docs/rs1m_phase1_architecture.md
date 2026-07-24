# RS1m Phase 1 Architecture

```text
TUI / application orchestration
            |
            v
      future RS services
            |
            v
moo-domain: Symbol, OneMinuteBar, RS1mSample, BenchmarkRegistry
            ^
            |
MOOMOO adapters / persistence implementations (future phases)
```

- `moo-domain` owns the RS1m contracts and `BenchmarkRegistry`.
- `BenchmarkRegistry` is the only owner of default/override benchmark mapping.
- `ETF25` in `moo-domain::etf25` is the benchmark whitelist. It includes the
  required default `QQQ` plus the existing 25 approved sector ETFs.
- The pre-existing application sector ETF manifest remains the source for the
  approved sector list and is consumed by application ETF membership behavior;
  it is not a second benchmark mapping.
- Phase 1 configuration is in-memory. No persistence, network, subscription,
  historical download, calculation, or rendering is introduced.
- The current application uses single-thread/event-loop ownership for mutable
  configuration. `BenchmarkRegistry` itself has no global mutable state and is
  safe to move behind an immutable snapshot or a caller-owned lock later.
- Domain contracts import no TUI, OpenD, SDK, adapter, or persistence modules.
