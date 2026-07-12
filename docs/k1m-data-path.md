# K_1M Data Path

## Status

This document describes the daemon/OpenD K_1M data path used to calculate the relative-strength text value.

## Official protocol IDs

| Operation | Protocol ID | Description |
|---|---|---|
| Qot_Sub | 3001 | Subscribe to `SubType_KL_1Min` |
| Qot_GetSubInfo | 3003 | Subscription reconciliation (diagnostic) |
| Qot_GetKL | 3006 | Subscribed real-time K-line history (requires prior subscription, max 1000) |
| Qot_UpdateKL | 3007 | Real-time K-line push updates |
| Qot_RequestHistoryKL | 3103 | Historical K-line API (different quota, not used for RS initialization) |

## Subscription-before-GetKL

OpenD requires an active K_1M subscription before calling `Qot_GetKL`. The daemon `ensure_kline_opend_subscription` in `service_opend_feeds.rs` handles this. `KlinePeriod::Min1` maps to `SubType::Kl1min`.

## Feed ownership

`FeedLeaseOwner::RelativeStrength` is a dedicated owner for K_1M leases. It coexists with `Session(SubscriberId)` and `CoreSymbols` in the `FeedLeaseTable`. Multiple owners sharing the same `(Security, KlinePeriod::Min1)` deduplicate to one upstream subscription.

## Initialization workflow

```text
1. Push routers started (start_push_routers)
2. register_relative_strength_kline_feeds called
3. ensure_symbol_feeds_for_impl → lease + OpenD subscribe
4. Qot_GetKL(391) → subscribed real-time history
5. Seed candles_cache + kline_cache
6. Qot_UpdateKL pushes incrementally update both caches
```

Steps 1-3 ensure the subscription exists. Step 4 uses the **subscribed real-time GetKL path** (protocol 3006), NOT the historical `RequestHistoryKL` path (3103). GetKL returns subscribed real-time candlesticks; it requires a prior subscription.

## UpdateKL push

Protocol 3007. Routed through `run_kline_push_listener` in `fanout.rs` to `Inner::route_kline()` in `service_fanout.rs`. For K_1M, results are stored in both `candles_cache` (formatted `CandleView`) and `kline_cache` (normalized `KlineCandle`).

## Cache semantics

`KlineCache` (in `src/daemon/kline_cache.rs`) stores normalized `KlineCandle` entries:
- Keyed by `(Security, KlinePeriod)` with deduplication by `time_key`
- Bounded to 1000 entries per key
- Same-minute pushes replace existing entries
- Seeds from GetKL and UpdateKL

## Restart behavior

K_1M leases are NOT persisted in Phase 325. On daemon restart, the relative-strength feature must re-acquire leases and re-fetch history via `register_relative_strength_kline_feeds`. The `kline_cache` is in-memory only.

## RTH boundary

The daemon remains a generic K_1M transport/cache. The TUI relative-strength layer applies RTH 09:30–15:59 filtering using `TradingDate` and `minute_index` types.

## IPC integration

Phase 326 exposes cache-first snapshots and subscriber-scoped updates through the feature-specific `EnsureRelativeStrengthK1m` boundary documented in [`ipc-k1m-stream.md`](ipc-k1m-stream.md). The request always initializes Min1 with GetKL(391), returns at most trailing 391 raw candles, and uses subscriber-owned temporary leases released on disconnect. IPC carries normalized raw candles only; TUI conversion and relative-strength calculation remain future work.
