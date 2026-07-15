# Stock Detail snapshot page

Phase 424 adds a minimal read-only Stock Detail page reachable from an Industry constituent, Watchlist row, or Top30 row.

## Data path and request budget

```text
Enter selected canonical Security
 -> immediate StockDetail Loading state
 -> background typed IPC GetSnapshot
 -> daemon SnapshotCache lookup
 -> Qot_GetBasicQot on cache miss
 -> typed GetSnapshotResult event
 -> page/generation/security/connection fence
 -> Loaded or Error rendering
```

Request budget:

- Snapshot cache hit: **0 OpenD requests**.
- Snapshot cache miss: **1 batched Qot_GetBasicQot request** for the selected canonical Security.
- No temporary `Sub`, no `UnSub`, no subscription-table mutation, and no per-field requests.

This reuses `IpcRequest::GetSnapshot`, `DaemonService::get_snapshot`, `SnapshotCache`, and the existing OpenD BasicQuote client path. Partial results remain representable as `GetSnapshotResult { quote: None, ... }`.

## Scope

Displayed fields are limited to name, canonical market/code, Last, Change, Change %, Open, High, Low, Prev Close, Volume, Turnover, and Last Updated. Missing fields use placeholders or an explicit no-quote message. The page intentionally has no chart, K-line, order book, time-and-sales, options, news, alerts, orders, positions, fundamentals, or comparison features.
