# Phase 184: Realtime Watchlist Dashboard View Proposal

## Classification: `RESOLVED`

## 1. Pre-flight `git status --short`

```text
Clean.
```

## 2. Baseline commit hash

`79af691a6808754c6c32efcd7ea07ad2bcd45994` — phase183: market data view operational baseline closure

## 3. Which AGENTS path was read

`code/AGENTS.md`

✅ Read and followed.

## 4. Baseline/governance/recent report read confirmation

Read and followed:

- `code/docs/daemon_operational_baseline.md`
- `code/docs/post_baseline_change_governance.md`
- `code/docs/market_data_view_baseline.md`
- `reports/phase-178-market-data-query-view-report.md`
- `reports/phase-179-market-data-view-diagnostics-and-partial-failure-hardening-report.md`
- `reports/phase-181-watchlist-market-data-view-report.md`
- `reports/phase-182-watchlist-market-data-view-group-filtering-and-guard-hardening-report.md`
- `reports/phase-183-market-data-view-operational-baseline-closure-report.md`
- `code/tasks/templates/phase-change-proposal-template.md`

## 5. Files changed/added

| File | Change |
|---|---|
| `tasks/proposals/phase-185-realtime-watchlist-dashboard-view-proposal.md` | Added Phase 185 proposal for a read-only realtime watchlist dashboard aggregate view. |
| `reports/phase-184-realtime-watchlist-dashboard-view-proposal-report.md` | Added Phase 184 proposal-only completion report. |

## 6. Confirmation daemon runtime behavior was not changed

Confirmed.

This phase only adds proposal/report documentation. No daemon, IPC, API, client, OpenD, or runtime behavior files were modified.

## 7. Proposal summary

The proposal recommends a new additive daemon-side read-only aggregate capability:

```text
GetWatchlistDashboardView
```

Its purpose is to package:

- existing watchlist-derived market data
- optional daemon status
- watchlist diagnostics
- last refresh visibility
- market-data partial-failure visibility

into one machine-readable response suitable for terminal/client dashboard startup and rendering.

The proposal explicitly keeps current market-data semantics unchanged and prohibits subscriptions, refresh, local calculations, rankings, and GUI work.

## 8. Key design decisions

1. The dashboard command is daemon/API only, not GUI/TUI/web.
2. The command is additive and read-only.
3. It should delegate to `GetWatchlistMarketDataView`/`get_watchlist_market_data_view()` rather than reimplement market-data logic.
4. It should optionally include `DaemonStatus` via `include_status: bool`.
5. It should preserve structured partial failures rather than collapsing to global failure.
6. It should not calculate technical indicators.
7. It should not sort, rank, or derive top movers.
8. It should not subscribe feeds or refresh watchlist membership.
9. Full `Security` identity remains authoritative.
10. Existing protocol authorities remain unchanged: `3004`, `3103`, `3223`.

## 9. Explicit answers to all required design questions

### 1. What problem does dashboard view solve beyond `GetWatchlistMarketDataView`?

It gives clients one startup-ready response containing watchlist market data plus read-only daemon diagnostics. That reduces client-side fan-in and makes terminal/client rendering easier without changing market-data semantics.

### 2. Should dashboard view include raw market data only, or also daemon diagnostics?

It should include raw market data plus read-only daemon diagnostics.

### 3. Should dashboard view calculate technical indicators?

No.

### 4. Should dashboard view sort, rank, or filter symbols?

No sorting/ranking/filtering beyond explicit `group_name` selection and existing full-`Security` dedup.

### 5. Should dashboard view subscribe feeds or refresh watchlist?

No. It must remain read-only.

### 6. What inputs should the command accept?

Recommended minimal useful input:

```rust
GetWatchlistDashboardView {
    group_name: Option<String>,
    periods: Vec<KlinePeriod>,
    include_status: bool,
}
```

### 7. What should the output contain?

Recommended output:

```rust
WatchlistDashboardView {
    market_data: WatchlistMarketDataView,
    daemon_status: Option<DaemonStatus>,
    diagnostics: WatchlistDashboardDiagnostics,
}
```

### 8. How should partial failures be handled?

Preserve partial results:
- market-data errors stay per symbol/per period
- status retrieval errors are separate
- success-empty remains success-empty
- no global failure unless request validation fails

### 9. What tests are required?

At minimum propose tests for:
1. dashboard delegates to watchlist market-data view
2. includes daemon status summary if selected
3. preserves market-data partial errors
4. success-empty watchlist behavior
5. no subscription mutation
6. no feed ownership mutation
7. no refresh mutation
8. no `EnsureSymbolFeeds`
9. no `RefreshWatchlist`
10. no local calculation fields
11. full `Security` identity
12. serde roundtrip
13. no GUI dependency

### 10. What should the next implementation phase be called?

```text
Phase 185: Realtime watchlist dashboard view implementation
```

Expected report path:

```text
reports/phase-185-realtime-watchlist-dashboard-view-report.md
```

## 10. Quality gate results

| Gate | Result |
|---|---|
| `cargo fmt --check` | ✅ Passed |
| `cargo check` | ✅ Passed |
| `cargo test` | ✅ Passed (`423` library/binary/integration tests + `0` doc tests) |
| `cargo check --examples` | ✅ Passed |
| `cargo check --bins` | ✅ Passed |
| `cargo clippy --all-targets --all-features -- -D warnings` | ✅ Passed |
| `cargo tree -e normal \| grep -Ei "iced\|wgpu\|winit" \|\| true` | ✅ No GUI deps |
|
Note: repository tests depend on two pre-existing `/tmp` fixture files for persisted-state tests. They were created only to satisfy the existing suite; no repository code was changed.

## 11. Runtime verification statement

Not run.

This phase is proposal-only and intentionally makes no daemon runtime behavior changes. Per task guidance, runtime verification was not required. The Phase 183 acceptance probe was not rerun for this documentation-only phase.

## 12. No-GUI confirmation

✅ Confirmed.

No GUI/TUI/web code or GUI dependencies were added.

## 13. No local market-data calculation confirmation

✅ Confirmed.

No local market-data calculation was added.

## 14. No polling/retry-loop confirmation

✅ Confirmed.

No polling or retry-loop behavior was added.

## 15. Known remaining risks

- `cargo test` currently depends on two pre-existing persisted-state fixture files under `/tmp` (`/tmp/moo-persisted-fixture.json`, `/tmp/moo-malformed-fixture.json`). This is an existing test-environment dependency, not a Phase 184 change.

## 16. Actual commit hash

`c15296f885aad64ce16d84324188e1de7ac83cde` — docs: add phase184 watchlist dashboard proposal

## 17. Final `git status --short`

```text
Clean.
```
