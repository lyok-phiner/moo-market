# TUI Relative-Strength K_1M Ingestion

The TUI owns one persistent `RelativeStrengthFeatureState`, containing the Phase 324 engine, requested full-security set, per-security readiness/error state, and live same-time overrides. Renderers do not mutate or calculate relative strength.

## Startup and reconnect

After watchlist membership is loaded, the live IPC session requests the resolved benchmark (`US.QQQ` by default) plus all current Watchlist securities through `EnsureRelativeStrengthK1m`. Full `Security` identity is deduplicated and the benchmark does not depend on Watchlist membership. Reconnect marks existing engine data stale/loading and reissues the request on the new subscriber session; fresh snapshots merge idempotently. The daemon answers `AlreadyReady` only when its normalized K_1M cache passes explicit readiness checks: requested full-Security identity, chronological order, valid positive official-open boundary, known latest date, and session freshness. Closed/weekend/after-hours reuse requires a completed 16:00 session or supported 13:00 half-day; during an active new session, prior-session-only cache is rejected and reinitialized. A current-session partial series is reusable once the official-open boundary exists. Halted symbols are not treated as closed in the explicit fallback buckets: opening-auction safety 09:25:00–09:29:59 Eastern, regular session 09:30:00–15:59:59, and closing-auction/state-delivery grace 16:00:00–16:05:00 inclusive. Prior-date cache is stale throughout those buckets, while current-date cache with an official open remains usable. Unknown/unavailable market state follows the same fail-closed buckets and permits completed-cache reuse only afterward. Explicit OpenD Regular/Auction is active regardless of clock; explicit Closed, AfterHours, and PreMarket are authoritative inactive classifications. Symbol and benchmark histories must share one trading date; otherwise the symbol remains `DateMisaligned`/pending, and a stale benchmark leaves dependent symbols without a computable benchmark.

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

`App::relative_strength_cells` exposes the immutable minute-cell array to the pure Braille chart model. The chart builder selects the visible minute window and maps each minute to one Braille character using a single vertical dot column. This preserves an independent positive or negative semantic style for every minute. A separate pure time-axis model converts the visible start/end minute indices to aligned `HH:MM` anchors without inspecting present-point count, so missing minutes do not shift time context. Rendering only applies model-provided positions and roles; it does not parse candles, select dates, calculate returns, or mutate the engine.
