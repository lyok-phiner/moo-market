# Phase 168: Runtime Watchlist Refresh Command — Architecture Proposal

## Problem statement

The daemon currently supports runtime watchlist refresh through `IpcRequest::RefreshWatchlist`, but the underlying implementation (`refresh_configured_watchlist_and_subscribe`) bypasses market-state gating: it subscribes all watchlist symbols unconditionally instead of checking `Qot_GetMarketState = 3223`.

This proposal defines a proper runtime watchlist refresh that respects the same market-state gating rules as startup feed acquisition.

## Current baseline behavior

1. **At startup**: `startup_feed_acquisition()` loads watchlist + persisted candidates, queries `Qot_GetMarketState = 3223`, subscribes only `Open` symbols.
2. **At runtime**: `RefreshWatchlist` IPC calls `refresh_configured_watchlist_and_subscribe()` which subscribes **all** watchlist symbols without market-state gating.
3. Manual `SubscribeEvents` / `EnsureSymbolFeeds` bypasses market-state gating as an explicit user override.
4. Persisted subscription intent is loaded at startup only — no runtime re-read.
5. `DaemonStatus` exposes startup feed status but not per-refresh history.

## Proposed behavior

### IPC shape

**Keep** existing `RefreshWatchlist` request (already in `IpcRequest`).

**Replace** `refresh_configured_watchlist_and_subscribe` with a market-state-gated variant:

```
RefreshWatchlist
  -> refresh watchlist from OpenD (GetUserSecurityGroup=3222)
  -> dedup candidates (watchlist + persisted intent)
  -> query Qot_GetMarketState = 3223 for candidates
  -> subscribe only Open symbols
  -> SkipAutoSubscribe for Closed/Unknown
  -> return RefreshWatchlistResult (extend existing ack)
```

**Existing ack** `IpcResponse::RefreshWatchlistAck` can be extended with structured result data instead of changing the response type.

### Recommended IPC response shape

```rust
pub struct RefreshWatchlistResult {
    pub snapshot: WatchlistSnapshot,
    pub candidates: Vec<Security>,
    pub subscribed: usize,
    pub skipped: usize,
    pub decisions: Vec<RefreshWatchlistDecision>,
}

pub struct RefreshWatchlistDecision {
    pub security: Security,
    pub state: MarketSessionState,
    pub action: StartupFeedAction,
    pub reason: String,
}
```

Alternatively, reuse `StartupFeedAcquisitionResult` directly since the semantics are the same: candidate set → market-state gate → subscribe/skip.

### Candidate universe rules

- **Watchlist symbols**: Always included after refresh.
- **Persisted subscription intent**: Merged and deduplicated by full `Security` identity, same as startup.
- **Manually subscribed symbols** (via IPC `SubscribeEvents` / `EnsureSymbolFeeds`): NOT removed or unsubscribed. Refresh only adds/subscribes candidates; it does not release existing manual subscriptions.
- **Symbols removed from custom groups**: If they are not in the new watchlist, and not in persisted intent, AND not manually subscribed → they are still not actively released by refresh. Delayed unsubscribe will eventually clean up if no lease holds them.

### Market-state gating rules

Same as startup:

| Decision | Action |
|---|---|
| `MarketSessionState::Open` | `SubscribeBasic` |
| `MarketSessionState::Closed` | `SkipAutoSubscribe` |
| `MarketSessionState::Unknown` | `SkipAutoSubscribe` |

### Persisted subscription intent interaction

- Persisted intent is **not** re-read from disk during refresh. The in-memory copy loaded at startup is used.
- This avoids disk IO in the IPC hot path and keeps the refresh lightweight.
- If persisted intent needs updating, a separate IPC command or config reload can be proposed later.

### Status/observability

- The last refresh result should be stored in `DaemonStatus` as `last_refresh: Option<RefreshWatchlistResult>`.
- This makes refresh history observable through `GetStatus`.
- Diagnostic `DaemonDiagnosticsStatus` is not affected.

### Failure/error semantics

| Failure | Behavior |
|---|---|
| OpenD `GetUserSecurityGroup` fails | Return error to IPC client. Existing watchlist preserved. |
| OpenD `Qot_GetMarketState` fails for some/all symbols | Fall back to policy heuristics (same as startup). Subscribes if fallback says Open. |
| Partial symbol classification failure | Each symbol gets its own decision. Failed symbols get `SkipAutoSubscribe` with error reason. |
| Empty custom group list | Return success with 0 candidates. No subscriptions affected. |
| Duplicate symbols | Dedup by full `Security` identity. |
| Unsupported markets | OpenD market-state response handles this per-market. No special daemon logic needed. |

### Explicit non-goals

1. **No new persistent state**: No new files or on-disk state.
2. **No automatic refresh**: No polling loop or timer-based refresh.
3. **No release of manual subscriptions**: Refresh does not undo manual `SubscribeEvents` / `EnsureSymbolFeeds`.
4. **No persisted intent re-read**: Persisted state file is not read during refresh.
5. **No startup-feed status overwrite**: Refresh results go to `last_refresh`, not `startup_feed`.
6. **No config reload**: `DaemonRuntimeConfig` is not updated at runtime.
7. **No `Qot_GetKL = 3110` usage**: K-line path remains `Qot_RequestHistoryKL = 3103`.

## OpenD official/source evidence

### `GetUserSecurityGroup = 3222`

- Used by the project at `src/opend/watchlist.rs:24`: `pub const QOT_GET_USER_SECURITY_GROUP_PROTO_ID: u32 = 3222;`
- Official OpenD v10.7 documentation: `GetUserSecurityGroup` protocol ID 3222.
- Verified at startup in every daemon session.
- Fallback: `MOO_OVERRIDE_WATCHLIST_IDS=true` switches to 3202 for older OpenD versions.

### `Qot_GetMarketState = 3223`

- Used by the project at `src/opend/market_state.rs`.
- Proven at runtime in every daemon startup (Phase 151+).
- Raw state values (10=AfterHours, etc.) documented in `docs/daemon_market_session_policy.md`.

### `Qot_RequestHistoryKL = 3103`

- Used by the project at `src/opend/request_history_kline.rs`.
- Proven at runtime for AAPL/NVDA K-line in every verification run since Phase 144.
- Legacy `Qot_GetKL = 3110` is not used by daemon fetch-on-miss.

## Affected files/modules

| File | Change |
|---|---|
| `src/daemon/service.rs` | Replace `refresh_configured_watchlist_and_subscribe` body with market-state-gated logic. Add `last_refresh` field to `Inner`. Add `last_refresh()` accessor. |
| `src/daemon/lifecycle.rs` | Add `last_refresh: Option<RefreshWatchlistResult>` to `DaemonStatus`. |
| `src/daemon/service.rs` | Add `RefreshWatchlistResult` and `RefreshWatchlistDecision` structs (or reuse `StartupFeedAcquisitionResult`). |
| `src/daemon/mod.rs` | Export new types. |
| `src/ipc/handlers.rs` | Update `RefreshWatchlist` handler to return structured result. |
| `src/ipc/message.rs` | Update `RefreshWatchlistAck` to include result data. |
| `src/client.rs` | Update `refresh_watchlist` client helper if it exists. |
| `tests/daemon_tests.rs` | Add service tests for runtime refresh market-state gating. |
| `tests/ipc_tests.rs` | Add serde/IPC roundtrip tests for new response types. |

## Runtime verification plan for implementation phase

1. Normal daemon session.
2. Call `RefreshWatchlist` IPC via `phase163_operational_acceptance_probe` or dedicated probe.
3. Verify `GetStatus` shows `last_refresh` with decisions.
4. Verify only `Open` symbols are subscribed (none in current AH session).
5. Diagnostic force-fail session to verify refresh failure behavior.
6. K-line verification: AAPL/NVDA 3m/15m/1h still work.
7. Manual `EnsureSymbolFeeds` still works and is not affected by refresh.

## Tests/guards to add or update

- `refresh_watchlist_respects_market_state_gating`: Watchlist refresh with fake client, verify Open symbols subscribed and Closed skipped.
- `refresh_watchlist_preserves_manual_subscriptions`: Verify manually subscribed symbols are not unsubscribed by refresh.
- `refresh_watchlist_empty_groups`: Verify graceful handling.
- `refresh_watchlist_failure_preserves_existing`: Verify error does not corrupt existing watchlist.
- `RefreshWatchlistResult` serde roundtrip.
- `DaemonStatus` includes `last_refresh` in serde roundtrip.

## Rollback/fallback considerations

- If `Qot_GetMarketState` fails during refresh, fall back to policy heuristics (same as startup path).
- If `GetUserSecurityGroup` fails entirely, return error to client. Existing watchlist and subscriptions are preserved.
- The feature can be disabled by not calling the IPC command. No config flag needed.

## Implementation recommendation

1. **Reuse `StartupFeedAcquisitionResult`** for the refresh result type instead of creating parallel structs. The semantics are identical.
2. **Factor out the market-state gating loop** from `startup_feed_acquisition` so it can be reused by refresh.
3. **Store refresh result** in `DaemonStatus.last_refresh` but do NOT overwrite `startup_feed`.
4. **Keep `startup_feed` as the startup-only record** — it preserves the historical first acquisition.

## Answers to required analysis questions

### 1. Does refresh auto-subscribe?

**Yes.** Refresh should auto-subscribe based on market state, following the same rules as startup:
- `Open` → `SubscribeBasic`
- `Closed` / `Unknown` → `SkipAutoSubscribe`

**Justification**: A refresh that only refreshes the cache without subscribing would not be useful. The startup path already proves market-state gating works. Runtime refresh should behave consistently.

### 2. What happens to manual subscriptions?

**Manual subscriptions are preserved.** Refresh adds/subscribes new candidates. It never unsubscribes symbols that were manually subscribed through `SubscribeEvents` or `EnsureSymbolFeeds`. The delayed-unsubscribe infrastructure handles eventual cleanup when no leases remain.

### 3. What happens to symbols removed from custom groups?

- **If auto-managed only**: They remain subscribed if other leases hold them. Eventually delayed unsubscribe cleans up.
- **If manually subscribed**: They remain subscribed (manual override).
- **If persisted intent exists**: The persisted intent merged with watchlist during candidate construction keeps them as candidates, so they remain.

The refresh does not explicitly "remove" symbols. It rebuilds the candidate universe and runs gating. Any symbol no longer in the candidate universe but still subscribed will decay through existing delayed-unsubscribe mechanics when all leases expire.

### 4. How are refresh decisions observed?

**Both**: The IPC response should include the full result, and the result should be stored in `DaemonStatus.last_refresh` for later observation.

### 5. What is failure behavior?

See "Failure/error semantics" table above.

### 6. Does this require new persistent state?

**No.** The refresh uses existing in-memory state (watchlist snapshot, persisted intent in memory, existing lease infrastructure).

### 7. What should the next implementation phase be called?

**Phase 168**: `"Runtime market-state-gated watchlist refresh command"`

Report path: `reports/phase-168-runtime-watchlist-refresh-command-report.md`

## Runtime verification (proposal phase)

Daemon runtime behavior was not changed in this proposal phase. The operational acceptance probe was not run because no code was changed.

## Report path for implementation phase

`reports/phase-168-runtime-watchlist-refresh-command-report.md`
