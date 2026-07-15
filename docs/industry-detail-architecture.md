# Industry Detail architecture

Industry Detail is a daemon-owned OpenD data path presented by the TUI through typed IPC.

## Data path

```text
Dashboard canonical Industry selection
 -> TUI GetIndustryDetail IPC request
 -> DaemonService::get_industry_detail
 -> IndustryDetailCache lookup / single-flight load
 -> Qot_GetPlateSecurity (3205)
 -> one batched Qot_GetSecuritySnapshot (3203)
 -> typed IndustryDetailResult IPC response
 -> TUI worker thread and async event channel
 -> generation/code/page/connection fence
 -> page state and pure rendering
```

OpenD protocol IDs remain owned by `src/opend/protocol_ids.rs`. The TUI does not construct Proto requests or connect directly to OpenD.

## Request budget

| Request state | OpenD request budget |
|---|---:|
| Cold or forced detail load | 1 × `Qot_GetPlateSecurity` 3205 + 1 batched `Qot_GetSecuritySnapshot` 3203 |
| Fresh daemon cache hit | 0 |

The daemon logs `request_count=2` for a loaded result and `request_count=0` for a cache hit. Per-key locking coalesces concurrent loads.

## State ownership and recovery

- `DaemonService` owns the bounded detail cache and stale fallback policy.
- Typed IPC carries `IndustryDetailResult`, including cache/stale/connection metadata.
- The TUI starts blocking IPC work outside the render loop and receives completion through its detail event channel.
- An event is accepted only when page, canonical Industry code, request generation, and connection generation fences match.
- Late events are discarded with a literal bounded reason such as `page_closed`, `industry_code_mismatch`, or `generation_mismatch`.
- The TUI stores last-good detail results by canonical Industry code so refresh starts do not blank already loaded data.
- Dashboard selection and Detail return use `selected_industry_for_detail()` and canonical-code reconciliation. Reorder preserves the code; removal falls back to the clamped prior logical index; an empty result clears selection.

## Cache and refresh policy

The authoritative constants are:

- `src/daemon/industry_detail_cache.rs`
  - `INDUSTRY_DETAIL_CACHE_TTL`
  - `INDUSTRY_DETAIL_STALE_TTL`
  - `INDUSTRY_DETAIL_CACHE_MAX_ENTRIES`
- `src/tui/app_detail.rs`
  - `INDUSTRY_DETAIL_REFRESH_INTERVAL`

At the completed milestone these correspond to a seven-second fresh cache, one-hour stale usable interval, 32 cache entries, and seven-second automatic detail refresh. `d` requests a forced refresh.

## Diagnostics

`MOO_TUI_DIAGNOSTICS_PATH` opt-in enables the bounded diagnostics implemented in `src/tui/industry_detail_diagnostics.rs`.

- It is disabled when the environment variable is absent.
- It writes no default `/tmp` path.
- It records only key/action and canonical selection/fence metadata; no quote payloads, account data, or constituent payloads are dumped.
- Individual lines are capped at 1,024 characters.
- File growth stops at 1 MiB.
- File-open/write failures do not affect product behavior.
