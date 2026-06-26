# Daemon Market Session Policy Architecture

## Purpose

The daemon uses market session state to decide whether to:
- Subscribe to realtime quote feeds (open market)
- Use historical data fallback (closed market)
- Avoid destructive assumptions (unknown market)

## Session State Model

```rust
pub enum MarketSessionState {
    Open,    // Market confirmed open
    Closed,  // Market confirmed closed
    Unknown, // Cannot determine (unsupported market, no calendar)
}
```

## Decision Output

```rust
pub struct MarketSessionDecision {
    pub state: MarketSessionState,
    pub reason: String, // Debug-friendly explanation
}
```

## Market Coverage

| Market | Status | Implementation |
|---|---|---|
| US (NYSE/Nasdaq) | Supported | `UsMarketSession` in `runtime_policy.rs` |
| HK | Not implemented | Returns `Unknown` |
| CN | Not implemented | Returns `Unknown` |
| Others | Not implemented | Returns `Unknown` |

## US Market Policy

- Hours: Monday-Friday, 09:30-16:00 Eastern Time
- Timezone: DST-aware heuristic (EDT -4 Apr-Oct, EST -5 otherwise)
- Holidays: Not implemented (`NoHolidayProvider` returns false)
- Limitations: No full exchange calendar, no early closes, no DST transition edge cases

## Behavior Matrix

| State | Subscription | GetCandlesView |
|---|---|---|
| Open | Subscribe realtime via `Qot_Sub` | Cache-first + fetch-on-miss |
| Closed | No auto-subscribe | Historical fetch via `Qot_RequestHistoryKL` |
| Unknown | No auto-subscribe | Historical fetch (conservative) |

## Related Documents

- `docs/daemon_runtime_logic.md` — overall daemon boundaries
- `docs/daemon_no_hardcoding_policy.md` — hardcoding prevention
- `docs/opend_protocol_ids.md` — protocol constants

## Daemon Startup Integration

The `OpenDMarketSessionProvider` is called during daemon startup after custom group bootstrap.
See `docs/daemon_startup_feed_acquisition.md` for the full startup sequence.
