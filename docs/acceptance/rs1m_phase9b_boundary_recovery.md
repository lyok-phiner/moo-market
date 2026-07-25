# RS1m Phase 9.B — Boundary and Recovery Acceptance

## Production Policy Matrix

| Case | Existing Policy | Owning Layer | Evidence |
|------|---------------|-------------|----------|
| Duplicate identical bar | Idempotent (Unchanged) | SessionCache::insert_bar | DaySeries::insert returns Unchanged |
| Duplicate corrected bar | Replaces previous | SessionCache::insert_bar | DaySeries::insert returns Replaced |
| Missing symbol minute | Returns None | SessionCache::bar | Option<&OneMinuteBar> |
| Missing benchmark minute | MissingBenchmarkBar status | SessionCache::calculate_minute | RS1mSampleStatus |
| Both missing | MissingBothBars status | SessionCache::calculate_minute | RS1mSampleStatus |
| Mismatched timestamps | Typed DomainError | calculate_rs1m | MismatchedMinute |
| Invalid numeric values | Rejected at construction | OneMinuteBar::try_new | DomainError |
| Same symbol benchmark | Typed DomainError | calculate_rs1m | SameTrackedAndBenchmarkSymbol |
| Out-of-session timestamp | Rejected | SessionCache::insert_bar | OutsideRegularSession |
| Previous session bar | Rejected | SessionCache::insert_bar | BarSessionMismatch |
| Query ordering | Chronological by minute index | RSStore::series | DaySeries::iter_present |
| NaN/Infinity | Rejected by Rs1mValue | Rs1mValue::try_new | DomainError |

## Duplicate Acceptance

| Case | Expected | Observed | Result |
|------|----------|----------|--------|
| Identical bar twice | Unchanged | Unchanged | PASS |
| Corrected close | Replaced | Replaced | PASS |

## Missing Data Acceptance

| Case | Expected | Observed | Result |
|------|----------|----------|--------|
| Missing symbol minute | None | None | PASS |
| Missing benchmark | MissingBenchmarkBar | MissingBenchmarkBar | PASS |
| Both missing | MissingBothBars | MissingBothBars | PASS |
| Multiple missing minutes | Gaps | Gaps | PASS |

## Late Data Acceptance

| Case | Expected | Observed | Result |
|------|----------|----------|--------|
| Late benchmark bar | Recalculates | Valid after recalc | PASS |

## Timestamp and Invalid Input Acceptance

| Case | Expected | Observed | Result |
|------|----------|----------|--------|
| Mismatched minutes | Typed error | MismatchedMinute | PASS |
| Out-of-session | Rejected | Err | PASS |
| NaN price | Rejected | Err | PASS |
| Infinity price | Rejected | Err | PASS |
| Same symbol benchmark | Typed error | SameTrackedAndBenchmarkSymbol | PASS |
| NaN Rs1mValue | Rejected | Err | PASS |
| Infinity Rs1mValue | Rejected | Err | PASS |
| Negative volume | Rejected | Err | PASS |
| Zero price | Rejected (positive required) | Err | PASS |

## Session Isolation

| Case | Expected | Observed | Result |
|------|----------|----------|--------|
| Reset clears state | Previous data gone | None | PASS |
| Previous session bar | Rejected | BarSessionMismatch | PASS |

## Symbol and Benchmark Isolation

| Case | Expected | Observed | Result |
|------|----------|----------|--------|
| Failing symbol doesn't affect others | Valid for AAPL, MissingTracked for MSFT | PASS | PASS |

## Query Ordering

| Case | Expected | Observed | Result |
|------|----------|----------|--------|
| Out-of-order insertion | Chronological query | 0, 1, 2 | PASS |

## Idempotency

| Operation | Expected | Observed | Result |
|-----------|----------|----------|--------|
| Same bar twice | Unchanged | Unchanged | PASS |

## Test Results

| Test | Result | What it proves |
|------|--------|---------------|
| 19 tests | PASS | Duplicate, missing, late, invalid, timestamp, session, isolation, ordering, NaN/infinity behavior |
