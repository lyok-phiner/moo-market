# Daemon Operational Baseline

## Purpose

This document records the current accepted daemon behavior at the Phase 164 closure. Any future change must preserve these invariants unless a new task spec explicitly amends them.

## Daemon startup flow

```
load config
├── MooConfig (OpenD host/port, timeouts)
└── DaemonRuntimeConfig (IPC path, watchlist mode, unsub delays, diagnostics)

connect to OpenD
run InitConnect

load server-side custom groups / watchlist symbols
├── mode configurable via MOO_WATCHLIST_BOOTSTRAP_MODE
└── CustomGroupsOnly by default

load persisted subscription intent
├── MOO_SUBSCRIPTION_STATE_PATH (default: data/subscriptions.json)
└── non-fatal on error (warn + empty list)

union + dedup candidate symbols
├── candidates = watchlist + persisted symbols
└── dedup by full Security identity (market + code + security_type)

query authoritative market state
├── Qot_GetMarketState = 3223
└── fallback to policy heuristics on OpenD failure

startup auto-subscribe
├── subscribe only Open symbols
├── SkipAutoSubscribe for Closed symbols
├── SkipAutoSubscribe for Unknown symbols
└── subscription happens per-symbol via restore_global_subscriptions

start IPC server
├── listen on MOO_IPC_SOCKET_PATH (default: /tmp/moo.sock)
└── handle GetStatus, SubscribeEvents, EnsureSymbolFeeds, GetCandlesView, etc.
```

## Market-state gating

- Authority: `Qot_GetMarketState = 3223` via `OpenDMarketSessionProvider`.
- Fallback: `MarketSessionPolicy` (policy-based heuristic) when OpenD fails.
- `raw_state` from OpenD response preserved diagnostically.
- `MarketSessionDecisionSource` distinguishes `OpenD` vs `PolicyFallback`.
- Persisted subscriptions are candidate intent only — they never bypass gating.

## Persisted subscription intent semantics

- Stored in JSON file at `MOO_SUBSCRIPTION_STATE_PATH`.
- Loaded at startup and merged into candidate universe.
- Never directly subscribed before market-state gating.
- Persisted state is updated after every subscription change.
- Non-fatal load failure → empty candidate list.

## `GetStatus` observability fields

| Field | Type | Description |
|---|---|---|
| `stats` | `DaemonStats` | OpenD request counters |
| `subscriber_count` | `usize` | Active IPC subscribers |
| `subscription_count` | `usize` | Active subscription leases |
| `pending_unsubscribe_count` | `usize` | Leases pending delayed unsub |
| `basic_quote_policy` | `BasicQuotePolicyStats` | BasicQuote lease state |
| `order_book_policy` | `OrderBookPolicyStats` | OrderBook lease state |
| `ticker_policy` | `TickerPolicyStats` | Ticker lease state |
| `kline_policy` | `KlinePolicyStats` | Kline lease state |
| `timeline_policy` | `TimelinePolicyStats` | Timeline lease state |
| `startup_feed` | `StartupFeedStatus` | Startup feed acquisition status |
| `diagnostics` | `DaemonDiagnosticsStatus` | Diagnostic override flags |

### `StartupFeedStatus`

```rust
pub enum StartupFeedStatus {
    NotRun,
    Success(StartupFeedAcquisitionResult),
    Failed(StartupFeedFailure),
}
```

- `NotRun` — acquisition has not executed.
- `Success` — complete decision set for all candidates.
- `Failed` — acquisition failed. `kind` distinguishes `RuntimeError` vs `DiagnosticForceFail`.

### `DaemonDiagnosticsStatus`

```rust
pub struct DaemonDiagnosticsStatus {
    pub startup_feed_force_fail: bool,
}
```

## K-line fetch behavior

- `GetCandlesView` returns cached data on cache hit.
- On cache miss, fetches via `Qot_RequestHistoryKL = 3103`.
- `Qot_GetKL = 3006` is subscription-required/non-primary for historical fetch-on-miss and must never be used by daemon fetch-on-miss.
- Works without prior `EnsureSymbolFeeds`.
- OpenD fetch error → `FeedDataStatus::Failed` (never `Ok + empty bars`).

## Diagnostic force-fail behavior

- Enabled via `MOO_STARTUP_FEED_FORCE_FAIL=1`.
- Normal acquisition runs first, then status is overwritten to `Failed`.
- `kind` = `DiagnosticForceFail` (distinguishable from `RuntimeError`).
- Daemon logs a WARN message at startup when enabled.
- `GetStatus` shows `diagnostics.startup_feed_force_fail = true`.
- Must not be used in normal production operation.

## Running the daemon

```bash
# Start OpenD first, then:
cargo run --bin moo-daemon

# Common env overrides:
MOO_OPEND_HOST=127.0.0.1
MOO_OPEND_PORT=11111
MOO_IPC_SOCKET_PATH=/tmp/moo.sock
MOO_SUBSCRIPTION_STATE_PATH=data/subscriptions.json
MOO_LOG_LEVEL=info
MOO_WATCHLIST_BOOTSTRAP_MODE=CustomGroupsOnly
```

## Running the operational acceptance probe

```bash
# With daemon running:
cargo run --example phase163_operational_acceptance_probe

# Expected output:
# === GetStatus ===
# diagnostics.startup_feed_force_fail = false
# startup_feed = Success
#   ...
# === GetCandlesView ===
# symbol: US.AAPL
#   3m   ok bars=100 ...
# ...
# probe_result: ACCEPTED

# Diagnostic force-fail verification:
# Terminal 1:
MOO_STARTUP_FEED_FORCE_FAIL=1 cargo run --bin moo-daemon

# Terminal 2:
cargo run --example phase163_operational_acceptance_probe
# Expected: startup_feed = Failed, kind = DiagnosticForceFail
```

## Quality gate command list

```bash
cargo fmt --check
cargo check
cargo test
cargo check --examples
cargo check --bins
cargo clippy --all-targets --all-features -- -D warnings
cargo tree -e normal | grep -Ei "iced|wgpu|winit" || true
```

Expected GUI dependency grep output: empty.

## Accepted invariants

Future phases must not break:

1. No GUI/TUI/web UI, no GUI dependencies.
2. No local market-data calculation (no 涨跌/涨跌幅).
3. No polling/retry loops.
4. `Qot_GetMarketState = 3223` is startup market-state authority.
5. `Qot_RequestHistoryKL = 3103` is historical K-line path.
6. `Qot_GetKL = 3006` must not be used by daemon fetch-on-miss.
7. Persisted subscriptions are candidate intent only — never directly subscribed before gating.
8. Dedup uses full `Security` identity (market + code + security_type).
9. OpenD errors must not become `Ok + empty bars`.
10. `SkipAutoSubscribe` does not block manual subscribe or historical K-line.
11. Daemon service/lifecycle must not contain hardcoded symbols, dates, protocol IDs, market assumptions, or paths outside config defaults.
12. Startup feed status must be observable through `GetStatus`.
13. Diagnostic force-fail must be distinguishable from real runtime error.

## Report history

- Phase 132–163: See `reports/phase-*.md` for detailed per-phase changes.
- Current baseline commit: Phase 164.
