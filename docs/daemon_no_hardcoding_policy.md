# Daemon No-Hardcoding Policy

## Classification Model

| Category | Definition | Examples |
|---|---|---|
| Configuration-owned | Set via env var. Daemon reads at startup. | `MOO_IPC_SOCKET_PATH`, `MOO_OPEND_HOST` |
| Policy-owned | Named module with tests. | `MarketSessionPolicy`, `default_lookback_days_for_period()` |
| Official protocol constant | Defined in OpenD protocol modules. | `Qot_RequestHistoryKL = 3103` |
| Client request passthrough | Supplied by IPC client. Not overridden. | symbol, K-line period, limit |
| Test/probe-only | Allowed only in `tests/`, `examples/`. | test symbols like `AAPL` |

## Forbidden in `src/daemon/service.rs`

- Calendar years as date ranges
- Protocol IDs as raw literals
- Stock symbols or custom group names
- Market session hours (must come from `MarketSessionPolicy`)
- Client request parameters overridden silently

## Allowed Code Patterns

```rust
// Policy-owned date range
let (begin, end) = runtime_policy::history_kline_date_range(&now, lookback);

// Protocol constant from opend module
use crate::opend::request_history_kline::qot_request_history_kl_proto_id;

// Client passthrough
service.candles_view(symbol, period, limit).await;
```

## Forbidden Patterns

```rust
// Hardcoded date range in daemon service
let begin = "2026-01-01 00:00:00";

// Protocol ID in daemon service
let proto_id = 3110u32;

// Symbol hardcoded in daemon service
if symbol.code == "AAPL" { ... }
```
