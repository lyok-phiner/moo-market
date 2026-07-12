# K_1M Data Path

## Status

This document describes the daemon/OpenD K_1M data path for the relative-strength heatmap.

## Official API mapping

| Operation | Protocol ID | Description |
|---|---|---|
| Qot_Sub | 3001 | Subscribe to `SubType_KL_1Min` |
| Qot_GetKL | 3110 | Initial history retrieval (requires prior subscription) |
| Qot_UpdateKL | 3111 | Real-time push updates |
| Qot_GetSubInfo | 3004 | Subscription reconciliation (diagnostic) |

## Subscription-before-GetKL

OpenD requires an active K_1M subscription before calling `Qot_GetKL`. The daemon `ensure_kline_opend_subscription` in `service_opend_feeds.rs` handles this. `KlinePeriod::Min1` maps to `SubType::Kl1min`.

## Feed ownership

`FeedLeaseOwner::RelativeStrength` is a dedicated owner for K_1M leases. It coexists with `Session(SubscriberId)` and `CoreSymbols` in the `FeedLeaseTable`. Multiple owners sharing the same `(Security, KlinePeriod::Min1)` deduplicate to one upstream subscription.

## GetKL

Maximum 1000 candles per request. For relative strength, 390 is the default (one full RTH session). The `Qot_GetKL` protocol (3110) is used. The existing `get_kline()` function in `src/opend/get_kline.rs` handles the request/response cycle.

## UpdateKL push

Protocol 3007 (Qot_UpdateKL). Decoded in `src/opend/subscribe.rs` via `decode_kline_push()`. Routed through `run_kline_push_listener` in `fanout.rs` to `Inner::route_kline()` in `service_fanout.rs`. For K_1M, results are stored in both `candles_cache` (formatted `CandleView`) and `kline_cache` (normalized `KlineCandle`).

## Cache semantics

`KlineCache` (in `src/daemon/kline_cache.rs`) stores normalized `KlineCandle` entries:
- Keyed by `(Security, KlinePeriod)` with deduplication by `time_key`
- Bounded to 1000 entries per key
- Same-minute pushes replace existing entries
- Seeds from GetKL and UpdateKL

## Initialization workflow

1. Push routers started (`start_push_routers`)
2. Relative strength K_1M leases acquired via `register_relative_strength_kline_feeds`
3. `ensure_kline_opend_subscription` handles OpenD subscribe
4. `refresh_candles_cache_if_missing` calls `request_history_kline` (3103) for history
5. UpdateKL pushes incrementally update cache

## Restart behavior

K_1M leases are NOT persisted to disk in Phase 325. On daemon restart, the relative-strength feature must re-acquire leases and re-fetch history. The `kline_cache` is in-memory only.

## RTH boundary

The daemon remains a generic K_1M transport/cache. The TUI relative-strength layer applies RTH 09:30–15:59 filtering using `TradingDate` and `minute_index` types.

## Future IPC integration

A future phase will expose K_1M data through a new `IpcRequest::GetKlineCandles` or similar IPC message, returning normalized `KlineCandle` entries to the TUI for relative-strength calculation.
