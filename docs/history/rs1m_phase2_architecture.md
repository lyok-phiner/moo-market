# RS1m Phase 2 Architecture

## Formula

For two already validated bars representing the same minute:

```text
tracked_return_1m   = tracked_close / tracked_open - 1
benchmark_return_1m = benchmark_close / benchmark_open - 1
RS1m                = tracked_return_1m - benchmark_return_1m
```

The stored value is a decimal return spread. `0.0025` means `+0.25` percentage
points. No rounding is performed by the calculator; `f64` is used and every
stored `Rs1mValue` is finite.

## Boundaries

- `moo_domain::Rs1mCalculator` / `calculate_rs1m` are stateless pure calculation
  APIs. They contain no history, cache, benchmark registry, current session, or
  mutable fields.
- `BenchmarkRegistry` resolves the benchmark before bars reach the calculator.
- A future Phase 3 `SessionCache` owns bars and RS history.
- A future alignment/orchestration layer creates missing-bar and session-status
  samples. The Phase 2 calculator receives two concrete bars and returns either
  `Valid` or a typed validation error.

## Canonical bar contract

`OneMinuteBar::minute_ts` is a UTC Unix-millisecond timestamp identifying the
start of the one-minute interval. It must be exactly minute-aligned. OHLC values
must be finite and positive, high/low must contain all OHLC values, and volume
must be nonnegative.

## Status ownership

`RS1mSampleStatus` reserves `MissingTrackedBar`, `MissingBenchmarkBar`,
`OutsideSession`, and invalid-bar statuses for future orchestration/validation
boundaries. The calculator directly produces `Valid`; mismatched minutes and
same-symbol input are typed calculation errors.

## Benchmark universe terminology

`moo_domain::ETF25` is the authoritative `BenchmarkUniverse` compatibility
constant and contains 26 selectable benchmarks: `QQQ` plus the existing 25
sector ETFs. The application-facing `APPROVED_ETF_CODES` is a derived 25-sector
membership view and is not an independent benchmark whitelist.

## Dependency direction and exclusions

```text
future application/session orchestration
                  |
                  v
stateless moo-domain RS1m calculator
                  |
                  v
canonical moo-domain contracts
```

Phase 2 adds no MOOMOO/OpenD access, subscriptions, async channels, threads,
timers, persistence, session cache, replay, historical retrieval, benchmark
lookup, cumulative/rolling RS, ranking, alerts, TUI, or chart rendering.
