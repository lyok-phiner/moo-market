# IPC K_1M Snapshot and Update Stream

## Schema

Clients request normalized one-minute history with `EnsureKlineHistory { securities, period, max_count }`. Phase 326 accepts only `KlinePeriod::Min1`; `max_count` must be 1 through 1000 and the relative-strength initialization path uses 390.

The daemon returns `KlineHistory { results }`, preserving requested order after full-`Security` deduplication. Each result has a typed status and raw normalized `KlineCandleView` values. Protobuf types, heat levels, minute indices, and RTH filtering are not exposed.

## Cache-first initialization

The IPC handler calls the Phase 325 service workflow rather than implementing another fetch path. Current-date cache is reused; empty or prior-date-only cache triggers subscription followed by `Qot_GetKL(390)`. `Qot_RequestHistoryKL` is not a fallback. Per-security failures remain partial results.

## Interest ownership

Interest is keyed by `(SubscriberId, Security, KlinePeriod)`. Interest is registered before initialization, so UpdateKL may race with the snapshot response. The feature-level `RelativeStrength` lease keeps upstream data alive; session interest controls only IPC fanout. Disconnect removes every interest for that subscriber without releasing the feature-level lease.

## Update events and race

After the daemon updates `KlineCache`, it emits `IpcEvent::KlineUpdated { candle }` only to interested sessions. Corrections with the same `time_key` are emitted. Consumers must upsert by `(Security, period, time_key)`; an event may arrive before or after the snapshot response, and either order converges.

## Backpressure

Both the daemon subscriber queue and IPC outbound queue are bounded at 256 entries. Routing uses `try_send`; a full queue drops the newest K_1M update and emits a structured warning. A slow subscriber therefore cannot block the OpenD router, while healthy subscribers continue independently.

## Future TUI boundary

A later phase may convert `KlineCandleView` into the TUI `MinuteCandle` model and apply RTH/session indexing. Phase 326 performs no TUI ingestion, relative-strength calculation, quantization, rendering, or theme work.
