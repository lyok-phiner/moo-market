# Phase 171: Runtime Watchlist Refresh Diff and Feed Ownership — Architecture Proposal

## Problem statement

The current `RefreshWatchlist` command tells the daemon "refresh from OpenD and apply market-state gating" but it does not tell the client **what changed**. The client cannot know:

- Which symbols were **added** to the watchlist since last refresh?
- Which symbols were **removed**?
- Which symbols are **unchanged**?
- Which symbols are **retained** because someone manually subscribed, not because of watchlist intent?
- Which symbols are **eligible for auto-managed release** because they are no longer in watchlist and have no other owner?

Additionally, the daemon has no explicit **feed ownership** model. Every subscription is tracked by lease counts, but there is no semantic label distinguishing "this subscription was created by startup auto-subscribe" from "this was created by manual IPC" from "this was created by runtime refresh."

## Current baseline behavior

Phase 168–169 established:

1. `RefreshWatchlist` refreshes server-side custom groups from OpenD (`GetUserSecurityGroup=3222`).
2. Candidates = refreshed watchlist + in-memory persisted intent (`restored_subscriptions`).
3. Dedup by full `Security` identity.
4. Market-state gating via `Qot_GetMarketState=3223`.
5. Subscribe only `Open` symbols; `SkipAutoSubscribe` for `Closed`/`Unknown`.
6. Manual subscriptions preserved — refresh never unsubscribes.
7. `DaemonStatus.last_refresh` stores `StartupFeedAcquisitionResult`.

## Proposed behavior

### Feed ownership model

Introduce an explicit `FeedOwnership` enum to label every subscription:

```rust
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum FeedOwnership {
    /// Created by startup auto-subscribe (Phase 151+ logic).
    StartupAuto,
    /// Created by runtime RefreshWatchlist command.
    RuntimeRefreshAuto,
    /// Created by manual IPC SubscribeEvents / EnsureSymbolFeeds.
    Manual,
    /// Restored from persisted subscription intent at startup.
    PersistedIntent,
}
```

Each `SubscriptionKey` in the subscription table can optionally carry an `Ownership` label. The label is set when the subscription is created and used to determine release eligibility.

### Refresh diff model

The refresh result should include a **diff** between the previous candidate universe and the new candidate universe:

```rust
pub struct RefreshWatchlistDiff {
    /// Symbols that are in the new universe but were NOT in the previous universe.
    pub added: Vec<Security>,
    /// Symbols that were in the previous universe but are NOT in the new universe.
    pub removed: Vec<Security>,
    /// Symbols present in both universes.
    pub unchanged: Vec<Security>,
    /// Symbols that would have been removed, but are retained due to manual subscription.
    pub retained_by_manual: Vec<Security>,
    /// Symbols that would have been removed, but are retained due to persisted intent.
    pub retained_by_persisted: Vec<Security>,
    /// Symbols removed from universe AND not retained by any other owner.
    /// Eligible for auto-managed feed release (delayed unsubscribe).
    pub eligible_for_auto_release: Vec<Security>,
}
```

### Candidate source model

| Source | Included in universe? | Ownership when subscribed |
|---|---|---|
| Watchlist/custom group (from OpenD) | ✅ Always | `RuntimeRefreshAuto` |
| Persisted subscription intent (from memory) | ✅ Always | `PersistedIntent` |
| Manual subscription (IPC) | ❌ Not in universe, but preserved | `Manual` |

A symbol can be in the candidate universe from multiple sources. Dedup uses full `Security` identity. The `added`/`removed`/`unchanged` classification is computed against the **previous refresh universe** (stored in memory).

### Release policy

- **Manual subscriptions** (`Ownership::Manual`): **Never released** by refresh.
- **Persisted intent** (`Ownership::PersistedIntent`): **Never released** by refresh unless the symbol is also removed from persisted intent explicitly.
- **Runtime refresh auto** (`Ownership::RuntimeRefreshAuto`): **May be released** if the symbol is in `eligible_for_auto_release` (not in new universe and no other owner). Release happens via existing delayed-unsubscribe mechanics.
- **Startup auto** (`Ownership::StartupAuto`): **May be released** under same conditions as runtime refresh auto.

The release does not happen immediately. The symbol is flagged as eligible and the existing delayed-unsubscribe drain loop handles eventual cleanup when all lease holders release.

### IPC return shape

Extend `RefreshWatchlistAck` with a `diff` field:

```rust
pub struct RefreshWatchlistAck {
    pub request_id: Option<u64>,
    pub snapshot: WatchlistSnapshot,
    pub result: StartupFeedAcquisitionResult,  // existing
    pub diff: Option<RefreshWatchlistDiff>,    // new
}
```

### Status observability

`DaemonStatus.last_refresh` should store a new type that includes both:

```rust
pub enum RefreshStatus {
    NotRun,
    Success(RefreshWatchlistResult),
    Failed(StartupFeedFailure),
}

pub struct RefreshWatchlistResult {
    /// The market-state gating result (existing fields).
    pub gating: StartupFeedAcquisitionResult,
    /// The diff from previous refresh (new).
    pub diff: RefreshWatchlistDiff,
}
```

## Required design decisions

### 1. What is the source-of-truth for watchlist membership?

**OpenD custom group snapshot** is the source-of-truth for watchlist membership.

Persisted intent is a **supplement** that keeps symbols in the candidate universe even if they were removed from the OpenD watchlist. This prevents accidental data loss when a user removes a symbol from a group but still wants it tracked via persisted intent.

### 2. What is feed ownership?

Four categories:

| Owner | Label | Created by | Release policy |
|---|---|---|---|
| `StartupAuto` | `FeedOwnership::StartupAuto` | `startup_feed_acquisition()` | May be released if eligible |
| `RuntimeRefreshAuto` | `FeedOwnership::RuntimeRefreshAuto` | `refresh_watchlist_runtime()` | May be released if eligible |
| `Manual` | `FeedOwnership::Manual` | IPC `SubscribeEvents` / `EnsureSymbolFeeds` | Never released by refresh |
| `PersistedIntent` | `FeedOwnership::PersistedIntent` | `restore_global_subscriptions()` at startup | Never released by refresh |

### 3. Should refresh release feeds for removed symbols?

**Yes, but only auto-managed feeds and only via delayed unsubscribe.**

- Symbols in `eligible_for_auto_release` (removed from universe, no manual/persisted ownership) should be marked for eventual release.
- The existing delayed-unsubscribe infrastructure handles the actual cleanup.
- Manual and persisted-intent subscriptions are never silently released.

### 4. How is added/removed/unchanged computed?

**Before/after snapshot comparison using full `Security` dedup key.**

The daemon stores the previous refresh universe as `HashSet<Security>` in `Inner`. On each refresh:
1. Compute new universe (watchlist + persisted intent, deduped).
2. `added = new_universe - previous_universe`
3. `removed = previous_universe - new_universe`
4. `unchanged = new_universe ∩ previous_universe`
5. For each removed symbol, check ownership:
   - If any active lease has `Ownership::Manual` → `retained_by_manual`
   - If any active lease has `Ownership::PersistedIntent` → `retained_by_persisted`
   - Otherwise → `eligible_for_auto_release`
6. Update `previous_refresh_universe` to `new_universe`.

### 5. How does market state interact with diff?

| Scenario | Behavior |
|---|---|
| Added + Open | Added to universe, subscribed. Diff: `added`, `gating.action = SubscribeBasic` |
| Added + Closed | Added to universe, not subscribed. Diff: `added`, `gating.action = SkipAutoSubscribe` |
| Removed + currently active | In `removed`. If auto-managed → `eligible_for_auto_release`. If manual/persisted → retained. |
| Unchanged + Open | Still in universe, already subscribed. Diff: `unchanged`. |
| Unchanged + Closed | Still in universe, not subscribed. Diff: `unchanged`. |
| Unknown market state | Treated like Closed per existing behavior. |
| OpenD market-state failure | Falls back to policy heuristics as existing behavior. |

### 6. What should IPC return?

The existing `RefreshWatchlistAck` is extended with `diff: Option<RefreshWatchlistDiff>`. The response remains structured and machine-readable. All fields are on the response; no separate query is needed.

### 7. What should `DaemonStatus.last_refresh` contain?

A new `RefreshWatchlistResult` struct containing both `gating: StartupFeedAcquisitionResult` and `diff: RefreshWatchlistDiff`. This provides both the market-state decisions and the diff in a single observable structure.

### 8. What tests are required?

| Test | Coverage |
|---|---|
| `added_symbol_appears_in_diff` | Symbol in new universe but not previous |
| `removed_symbol_appears_in_diff` | Symbol in previous universe but not new |
| `unchanged_symbol_appears_in_diff` | Symbol in both universes |
| `manual_subscription_retained` | Manually subscribed symbol not in new universe is in `retained_by_manual` |
| `persisted_intent_retained` | Persisted-intent symbol not in new universe is in `retained_by_persisted` |
| `eligible_for_auto_release` | Auto-managed symbol removed from universe is in `eligible_for_auto_release` |
| `full_security_dedup_diff` | `US.AAPL` and `HK.AAPL` are separate in diff |
| `closed_skip_auto_subscribe` | Closed symbol shows `SkipAutoSubscribe` in gating |
| `feed_ownership_label_set` | Subscription is created with correct ownership label |
| `refresh_status_serde` | `RefreshWatchlistResult` serializes/deserializes |
| `ipc_ack_serde` | Extended `RefreshWatchlistAck` roundtrips |
| `no_legacy_subscribe` | Guard: no `refresh_configured_watchlist_and_subscribe` |

### 9. Is any new persistent state required?

**No.** The previous refresh universe is stored in memory only (`Inner.previous_refresh_universe: HashSet<Security>`). Ownership labels are stored in-memory on each subscription entry.

If the daemon restarts, the diff starts fresh (previous universe is empty, so all current candidates appear as `added` on first refresh). This is acceptable because there is no pre-existing diff baseline after restart.

### 10. What is the next implementation phase?

**Phase 171**: `Runtime watchlist refresh diff and feed ownership implementation`

Expected report path:
`reports/phase-171-runtime-watchlist-refresh-diff-and-feed-ownership-report.md`

## Failure/error semantics

| Failure case | Behavior |
|---|---|
| OpenD `GetUserSecurityGroup` fails | Returns error. Previous universe and diff preserved. |
| OpenD `Qot_GetMarketState` fails | Falls back to policy heuristics. Diff computed normally. |
| Diff computation for partial universe | If some candidates fail classification, they are in `unchanged` with error annotation. |
| First refresh (no previous universe) | Previous universe is empty → all candidates show as `added`. |

## Affected files/modules (future implementation)

| File | Change |
|---|---|
| `src/daemon/service.rs` | Add `FeedOwnership` enum. Add ownership field to subscription tracking. Add `previous_refresh_universe` to `Inner`. Add diff computation in `refresh_watchlist_runtime()`. |
| `src/daemon/lifecycle.rs` | Add `RefreshWatchlistResult` to `DaemonStatus`. |
| `src/ipc/message.rs` | Add `diff` field to `RefreshWatchlistAck`. |
| `src/daemon/service.rs` | Add `RefreshWatchlistDiff` struct. |
| `src/daemon/mod.rs` | Export new types. |
| `tests/daemon_tests.rs` | Add diff + ownership tests. |
| `tests/ipc_tests.rs` | Add serde roundtrip tests. |

## Explicit non-goals

1. No GUI/TUI/web UI.
2. No local market-data calculation.
3. No polling/retry loop.
4. No new OpenD protocol guesses.
5. No replacement of `Qot_GetMarketState = 3223`.
6. No replacement of `Qot_RequestHistoryKL = 3103`.
7. No silent release of manual subscriptions.
8. No code-only dedup.
9. No reintroduction of `refresh_configured_watchlist_and_subscribe`.
10. No new persistent state files.
11. No automatic periodic refresh.

## Runtime verification plan for implementation phase

1. Normal daemon session.
2. Call `RefreshWatchlist` via Phase 168 probe (extended to print diff).
3. Verify `added`/`removed`/`unchanged` counts.
4. Verify `retained_by_manual` works by manually subscribing a removed symbol.
5. Diagnostic force-fail session to verify failure behavior.
6. K-line verification: AAPL/NVDA 3m/15m/1h still work.
7. `GetStatus.last_refresh` shows both gating and diff.
