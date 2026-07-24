# RS1m Phase 9.A — Functional Correctness Acceptance

## Formula

```text
tracked_return = tracked_close / tracked_open - 1
benchmark_return = benchmark_close / benchmark_open - 1
RS1m = tracked_return - benchmark_return
```

- Price fields: `open`, `close` from `OneMinuteBar`.
- No previous-minute dependency.
- Numeric type: `f64`.
- Comparison tolerance: `1e-12`.

## Session Contract

- Regular session: 09:30–15:59 America/New_York (EST/EDT).
- 390 one-minute intervals.
- Inclusive start (09:30 = minute 0), inclusive end (15:59 = minute 389).

## Benchmark Contract

| Scenario | Expected | Observed | Result |
|----------|----------|----------|--------|
| Default benchmark | QQQ | QQQ | PASS |
| Per-symbol override | Override wins | Override wins | PASS |
| Override isolation | Other symbols unchanged | Unchanged | PASS |

## Reference Oracle

- Implementation: `scripts/validation/rs1m_reference_oracle.py`.
- Independence: uses pure Python `float` arithmetic, no Rust imports.
- Fixture generation: run `python3 scripts/validation/rs1m_reference_oracle.py`.

## Fixture Inventory

| Fixture | Symbols | Benchmark | Minutes | Purpose |
|---------|---------|-----------|---------|---------|
| `reference_values.json` | AAPL, QQQ | QQQ | 1 | 6 formula cases |

## Numerical Acceptance

| Case | Expected | Observed | Result |
|------|----------|----------|--------|
| Rising series | 0.005 | 0.005 | PASS |
| Outperformance | 0.005 | 0.005 | PASS |
| Underperformance | 0.005 | 0.005 | PASS |
| Equal performance | 0.0 | 0.0 | PASS |
| Flat symbol | -0.005 | -0.005 | PASS |
| Flat benchmark | 0.01 | 0.01 | PASS |

## Full-Session Curve

| Symbol | Benchmark | Points | First | Last | Ordered | Result |
|--------|-----------|--------|-------|------|---------|--------|
| AAPL | QQQ | 390 valid | Minute 0 | Minute 389 | Yes | PASS |

## Missing Data

| Case | Behavior | Observed | Result |
|------|----------|----------|--------|
| 390-minute full session | All valid | All valid | PASS |
| Mismatched timestamps | Error returned | Error returned | PASS |

## Acceptance Tests

| Test | What it proves |
|------|---------------|
| 12 tests | Formula correctness, reference oracle match, full-session count, missing data, determinism, benchmark resolution |
