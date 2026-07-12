# IPC K_1M Snapshot and Update Stream

## Feature-specific request contract

Clients request relative-strength initialization with `EnsureRelativeStrengthK1m { request_id, securities }`. The period is always `KlinePeriod::Min1`, the initializer always requests exactly 391 raw boundary candles from GetKL when refresh is required, and no caller count is exposed. Requested securities are deduplicated by full `Security` identity while preserving first occurrence order.

The response is `KlineHistory { results }`. Each result contains a typed status and chronological raw normalized `KlineCandleView` values. A response returns at most the trailing 390 cached candles. The daemon stores raw session data; a later consumer applies RTH filtering.

## Cache-first initialization

The IPC path reuses the Phase 325 initializer. Current-date cache is reused; empty or prior-date-only cache triggers subscription followed by `Qot_GetKL(391)`. `Qot_RequestHistoryKL` is not a fallback. Per-security failures remain partial results.

## Temporary ownership and failure rollback

IPC demand uses `FeedLeaseOwner::RelativeStrengthSession(SubscriberId)`, not the permanent feature owner. Repeated requests by one subscriber are idempotent. Multiple subscribers share one upstream subscription through aggregate lease ownership.

For each new key the daemon registers interest, acquires the session lease, and initializes the snapshot. If subscription, GetKL, or validation fails, only that security's newly registered interest and session lease are rolled back. Other successful securities remain active.

Disconnect removes interests first, then releases matching session-owned leases. If another owner remains, upstream subscription remains. Releasing the final owner invokes the existing delayed K-line unsubscribe policy. Arbitrary IPC requests therefore cannot create indefinite permanent RelativeStrength leases.

## Update events and race

After updating `KlineCache`, the daemon emits `IpcEvent::KlineUpdated { candle }` only to interested sessions. Corrections with the same time key are emitted. An event may arrive before or after its snapshot response; consumers converge by upserting `(Security, period, time_key)`.

## Backpressure and response priority

The daemon subscriber event queue and IPC outbound queue each have capacity 256. K_1M event fanout uses `try_send`; a full subscriber queue drops the newest KlineUpdated event and logs a structured warning. Snapshot responses use the awaited request-response send path rather than the best-effort event fanout path, so event backpressure does not silently drop responses. Slow subscribers cannot block OpenD routing, and healthy subscribers continue independently.

## TUI ingestion boundary

IPC contains no protobuf, heat levels, minute indices, or RTH conversion. Phase 327 consumes this boundary through the conversion and lifecycle documented in [`tui-relative-strength-ingestion.md`](tui-relative-strength-ingestion.md). Rendering and theme work remain deferred.
