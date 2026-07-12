# TUI Relative-Strength K_1M Ingestion

The TUI owns one persistent `RelativeStrengthFeatureState`, containing the Phase 324 engine, requested full-security set, per-security readiness/error state, and live same-time overrides. Renderers do not mutate or calculate relative strength.

## Startup and reconnect

After watchlist membership is loaded, the live IPC session requests the resolved benchmark (`US.QQQ` by default) plus all current Watchlist securities through `EnsureRelativeStrengthK1m`. Full `Security` identity is deduplicated and the benchmark does not depend on Watchlist membership. Reconnect marks existing engine data stale/loading and reissues the request on the new subscriber session; fresh snapshots merge idempotently. The daemon answers `AlreadyReady` only when its normalized K_1M cache passes explicit readiness checks: requested full-Security identity, chronological order, valid positive official-open boundary, known latest date, and session freshness. Closed/weekend/after-hours reuse requires a completed 16:00 session or supported 13:00 half-day; during an active new session, prior-session-only cache is rejected and reinitialized. A current-session partial series is reusable once the official-open boundary exists. Halted symbols are not treated as closed during the conservative 09:30–16:00 Eastern active window: prior-date cache is stale, while current-date cache with an official open remains usable. Unknown/unavailable market state fails closed in that window and permits completed-cache reuse only when safely outside it. Symbol and benchmark histories must share one trading date; otherwise the symbol remains `DateMisaligned`/pending, and a stale benchmark leaves dependent symbols without a computable benchmark.

## Conversion and RTH filtering

`kline_view_to_minute_candle` is the single pure path used by history and events. It requires Min1, a US security, finite positive OHLC, and an exact OpenD `YYYY-MM-DD HH:MM:SS` time key interpreted directly as New York market wall time. It never uses local timezone, system clock, or update-time fallback. 09:30 maps to index 0, 15:59 to 389, and all premarket/16:00+/after-hours values are filtered. Blank state and full Security are preserved.

## Date selection and alignment

History is grouped implicitly by typed `TradingDate`; only the latest date per security is ingested. A non-benchmark symbol whose latest date differs from the resolved benchmark is marked `DateMisaligned` and is not merged. Later matching history/update converges through normal engine date handling.

## Snapshot/event race

Interest may deliver an event before the snapshot response. Live updates are retained by `(Security, time_key)` and overlaid while snapshot history is ingested, so an older snapshot cannot replace a newer same-minute event. Snapshot then event also converges through engine replacement. Duplicate updates are idempotent.

## Watchlist membership

Reload reconstructs the requested universe from current Watchlist membership plus the resolved benchmark. Newly present securities enter Loading and are included in the next live-session request. Removed securities are untracked and ignored locally. Phase 326 has no explicit unensure request; removed-symbol session leases remain until reconnect/disconnect, which is an acknowledged protocol limitation.

## State and retry

Feature state distinguishes NotRequested, Loading, Ready, Partial, Failed, and StaleLoading. Per-security state distinguishes Loading, Ready, subscription/GetKL/response failures, conversion failure, and date misalignment. Reconnect retries all current securities without an automatic request storm.

## Performance and future rendering

History conversion is linear in returned candles. Symbol updates are engine O(1); benchmark updates may recompute one minute across tracked symbols. No per-frame history conversion occurs. Future renderers should use read-only prepared engine access such as `App::relative_strength_latest` and must not import conversion or engine mutation APIs.

## Phase 328 read-only renderer boundary

`App::relative_strength_strip` returns only prepared trailing `HeatRenderCell` values and latest RS. Watchlist rendering maps those cells to centralized glyphs and semantic theme styles. It does not parse candles, select dates, calculate returns, quantize, or mutate the engine.
