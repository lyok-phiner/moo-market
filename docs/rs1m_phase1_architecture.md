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
- `ETF25` in `moo-domain::etf25` is the single benchmark whitelist. It includes
  the required default `QQQ` plus the existing 25 approved sector ETFs.
- The application sector ETF manifest derives its existing 25-symbol membership
  view from `moo_domain::ETF25[1..]`; it is not an independently maintained list.
- Phase 1 configuration is in-memory. No persistence, network, subscription,
  historical download, calculation, or rendering is introduced.
- The current application uses single-thread/event-loop ownership for mutable
  configuration. `BenchmarkRegistry` itself has no global mutable state and is
  safe to move behind an immutable snapshot or a caller-owned lock later.
- Domain contracts import no TUI, OpenD, SDK, adapter, or persistence modules.
