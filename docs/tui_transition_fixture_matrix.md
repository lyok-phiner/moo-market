# TUI Transition Fixture and Compatibility Matrix Preparation

## Scope and decision

Phase-060 prepares executable evidence requirements for any future high-risk
TUI navigation change. It changes no runtime transition, App field/authority,
key mapping, IPC request, daemon behavior, worker, generation/fence, live
session, renderer, or UI behavior.

The fixtures below are intentionally specified as **pre-change** evidence. No runtime fixture seam is added by this preparation phase. Phase-061 adds only
private `#[cfg(test)]` worker-channel injection/drain helpers; production
transition authority and transport behavior remain unchanged. A future
extraction may not claim that a transition is pure merely because its
visible destination can be named; it must run the corresponding scripted cases
against the existing and candidate implementations and preserve each observed
state/lifecycle outcome.

The owner remains:

```text
App main thread: page/focus/selection/pending/generation commit and acceptance
Feature worker: bounded operation execution and immutable outcome publication
Daemon: remote watchlist/market/subscription authority
```

## Existing executable evidence map

| Evidence family | Current location | Current protection | Gap to close before extraction |
|---|---|---|---|
| Stock Detail transition implementation | `src/tui/app_stock_detail.rs` | canonical origin variants, request and connection-generation acceptance are implementation-tested through existing TUI/detail suites | one scripted matrix that explicitly covers every origin, exit-before-result, and each fallback branch. |
| Detail-scroll precedence | `tests/phase377_detail_panel_scrolling_tests.rs` | focused detail consumes vertical/page/home/end actions before dashboard selection | retain as a prerequisite for any cross-panel transition change. |
| Group-tab focus/activation | `src/tui/app_group_picker_tests.rs` | tabs/symbol cursors independent; duplicate activation coalescing and generation fence behavior | add scripted timeout/error/stale-success/stale-error and live replacement ordering scenarios before movement. |
| Modal precedence | `src/tui/input.rs` tests; picker/help/manual tests | manual, help, picker, normal key precedence and Phase-057 helper partition | retain unchanged; a navigation fixture must start after mapped `Action`, never remap physical keys. |
| Rank identity reconciliation | `src/tui/app_rank_tests.rs` | selected full `Security` survives reorder; logical-index fallback and empty result behavior | retain for any shared identity predicate proposal. |
| Membership replacement | `src/tui/app_membership.rs`, `app_membership_rows.rs`, live tests | membership/epoch/generation checks, quote preservation, selection-by-security restoration, live restart | scripted navigation work must include membership replacement while a transition is pending. |
| Live wrapper lifecycle | `docs/tui_live_ipc_session_boundary.md`, live lifecycle tests | App session generation and obsolete-wrapper rejection | preserve separate from one-shot/navigation fixtures. |

## Stock Detail scripted transition fixtures

Future tests should use a deterministic `TuiIpcClient`/Unix-socket fixture or
an existing controlled App test seam. They must drive the public action/worker
boundary where possible, not call a new extraction helper directly.

| ID | Setup and trigger | Required observations | Owner under test |
|---|---|---|---|
| `SD-WATCHLIST-IDENTITY` | Dashboard Watchlist has A/B; select B; `Enter`; change/reorder rows before `Back` | page enters Stock Detail with B; origin records group/B/index/scroll; exit returns Watchlist focus and reselects B by full `Security`, not stale index | central `Enter` gate + stock-detail feature. |
| `SD-WATCHLIST-FALLBACK` | Open from Watchlist B at index N; remove B while detail is open; `Back` | current group restored; fallback is `min(N, rows.len()-1)` only when B absent; detail scroll restored then clamped | stock-detail restoration. |
| `SD-WATCHLIST-SCROLL` | Open from Watchlist with nonzero detail scroll; resize/model replacement changes detail height; `Back` | saved offset restored and bounded by current detail row/viewport limits | stock-detail + detail-scroll owner. |
| `SD-RANK-IDENTITY` | Open from selected rank `Security`; accepted rank refresh reorders rows; `Back` | PeriodRank focus restored; selected security found by full market-qualified identity and index follows its new location | stock-detail + rank reconciliation. |
| `SD-RANK-FALLBACK` | Open from rank entry; remove it in accepted result; `Back` | PeriodRank focus restored; saved logical index clamps; empty result clears both rank selection fields | stock-detail + rank feature. |
| `SD-ETF-IDENTITY` | Open from selected ETF; unified ETF sort changes while detail open; `Back` | ETF focus restored; selected index resolves original `Security` in latest unified projection | stock-detail + ETF owner. |
| `SD-ETF-FALLBACK` | Open from ETF then remove it from latest projection; `Back` | ETF index clamps or clears when empty | stock-detail + ETF owner. |
| `SD-EXIT-BEFORE-WORKER` | Enter detail; issue Back before controlled worker outcome | page returns to Dashboard; late outcome changes no page/detail state | App page predicate + stock-detail generation acceptance. |
| `SD-GENERATION-MISMATCH` | Start detail generation G; start/reopen or otherwise supersede G; publish G outcome | obsolete G outcome is ignored; only current generation/security is accepted | App/stock-detail generation owner. |
| `SD-CONNECTION-MISMATCH` | Enter detail with nonzero daemon connection generation; publish result after incompatible daemon generation | result is ignored; compatible zero/zero cases preserve existing behavior | App connection-generation acceptance. |

### Stock Detail fixture assertions

For every case assert at least: `TuiPage`, `MainPanelFocus`, source selection
identity/index, `current_group` where applicable, `DetailScroll::offset`,
`StockDetailPageState` presence/absence, request generation, and whether a late
worker outcome is applied. Do not assert or introduce a new generic event
freshness policy.

## Group activation scripted transition fixtures

The worker currently owns request construction, one-shot timeout, response
conversion, and outcome publication. App owns group cursor selection,
coalescing, pending/inflight records, generation, stale acceptance, model
replacement, and live replacement. Socket scripts must preserve those owners.

| ID | Setup and trigger | Required observations | Owner under test |
|---|---|---|---|
| `GA-DUPLICATE-COALESCE` | Activate group G twice before outcome | both pending references use the same generation; only one inflight map entry for G | App activation dispatch. |
| `GA-SUPERSEDE` | Activate G1 then G2 before G1 outcome | G2 has later generation/current pending group; G1 result cannot replace current state | App generation/current predicate. |
| `GA-REUSE-INFLIGHT` | G1 pending, activate G2, then choose G1 while G1 still inflight | G1 generation is reused; current pending group/generation match reused request; G2 completion is stale | App coalescing map. |
| `GA-TIMEOUT` | Socket delays beyond existing activation timeout | existing timeout text/result applies; pending clears only through current response path; no retry/new worker policy appears | group worker + App acceptance. |
| `GA-REMOTE-ERROR` | Socket replies WatchlistError for current group | daemon message reaches existing activation error/status behavior; model/live session remain as current behavior | worker response mapping + App error application. |
| `GA-STALE-SUCCESS` | Publish successful G1 after G2 becomes current | G1 is discarded before model/current_group/live changes | App stale predicate. |
| `GA-STALE-ERROR` | Publish error G1 after G2 becomes current | G1 error is discarded; it cannot replace current error/status/pending state | App stale predicate. |
| `GA-LIVE-ORDER` | Current successful activation returns view while old live wrapper is observable | exact order remains stop old live updates, clear flash, replace pending model/clamp selection/current group, restart live updates | App reload/live owner. |
| `GA-DISPATCH-FAILURE` | Controlled worker spawn/dispatch failure | no new generation/worker retry policy; existing pending/current-group behavior is retained exactly | worker/App boundary. |

### Group activation socket-script contract

A future socket script must capture the existing request variant and
`request_id == pending.generation`, then send the intended v1 response after
the test changes App selection/generation. It must not bypass
`GroupActivationWorker`, synthesize an App state commit, or substitute
one-shot transport behavior. Timeout tests must preserve the exact existing
`"Watchlist group activation timed out"` text.

## Cross-panel compatibility matrix

The following rows are executable case definitions. “Owner” names the
component that may commit the transition; it is not authorization to move that
owner.

| ID | Initial page / modal / panel / subfocus | Action | Expected result | Expected owner |
|---|---|---|---|---|
| `NAV-MANUAL-PRECEDENCE` | Dashboard / manual open / any / any | normal navigation key | mapped manual action or no action; no panel navigation | `input.rs`, then manual feature. |
| `NAV-HELP-PRECEDENCE` | Dashboard / help open / any / any | Esc/h/? and q | toggle help or central quit only; no dashboard navigation | `input.rs` + central dispatcher. |
| `NAV-PICKER-PRECEDENCE` | Dashboard / picker open / any / any | Up/Down/Enter/Esc | picker cursor/apply/cancel only | `input.rs` + picker feature. |
| `NAV-DETAIL-SCROLL` | Dashboard / no modal / DetailPanel / any | Up/Down/Page/Home/End | current handler mutates detail scroll but returns false, so normal dashboard selection routing continues; do not change this as an extraction side effect | central early gate + detail feature. |
| `NAV-WATCHLIST-SYMBOLS` | Dashboard / no modal / Watchlist / Symbols | Up/Down/Page/Home/End | Watchlist active selection moves/clamps; detail scroll resets where current behavior does | App + WatchlistContext. |
| `NAV-WATCHLIST-GROUPS` | Dashboard / no modal / Watchlist / Groups | Left/Right | group tab cursor/scroll only; symbol selection unchanged | App + visible-group feature. |
| `NAV-GROUP-ENTER` | Dashboard / no modal / Watchlist / Groups | Enter | begins/reuses generation-fenced group activation; no direct daemon state write | central gate + activation feature. |
| `NAV-WATCHLIST-ENTER` | Dashboard / no modal / Watchlist / Symbols | Enter | Stock Detail entry with Watchlist origin | central gate + stock-detail feature. |
| `NAV-RANK` | Dashboard / no modal / PeriodRank / n/a | Up/Down/Page/Home/End | rank selection uses current accepted result; full Security reconciliation remains | App + rank feature. |
| `NAV-RANK-ENTER` | Dashboard / no modal / PeriodRank / n/a | Enter | Stock Detail entry with PeriodRank origin | central gate + stock-detail feature. |
| `NAV-ETF` | Dashboard / no modal / EtfBenchmark / n/a | Up/Down/Page/Home/End | ETF selected index moves/clamps on latest unified projection | App + ETF feature. |
| `NAV-ETF-ENTER` | Dashboard / no modal / EtfBenchmark / n/a | Enter | Stock Detail entry with ETF origin | central gate + stock-detail feature. |
| `NAV-TAB-CYCLE` | Dashboard / no modal / any / any | Tab | existing focus cycle depends on ETF availability/detail visibility | central App transition. |
| `NAV-FOCUS-WATCHLIST` | Dashboard / no modal / non-Watchlist | w | Watchlist main focus | central App transition. |
| `NAV-FOCUS-WATCHLIST-SUB` | Dashboard / no modal / Watchlist | w | toggle group/symbol subfocus only | central + visible-group feature. |
| `NAV-FOCUS-RANK` | Dashboard / no modal / any | m | PeriodRank main focus | central App transition. |
| `NAV-DETAIL-EXIT` | Stock Detail / any modal state not applicable / n/a | Back or Quit | restore recorded origin; late outcome rejected | central precedence + stock-detail feature. |

## Reconciliation predicate review

### Candidate considered: `Security`-first index fallback

### Phase-061 executable baseline outcome

Phase-061 makes the Stock Detail origin/identity/fallback/late-worker and group
activation coalescing/supersession/reuse/stale-outcome cases executable in
`src/tui/app_transition_tests.rs`. The stale activation outcome fixture records
the baseline precisely: a stale response leaves the current pending Tech
activation intact and does not publish an activation error. This is regression
evidence, not an authorization to change activation lifecycle semantics.

The candidate predicate is conceptually:

```text
find saved full Security in current projection; otherwise clamp saved index;
empty projection returns no selection
```

It is **not extracted**. Evidence rejects a shared owner today:

- Watchlist uses it with group and detail-scroll restoration against model rows;
- Rank additionally maintains a canonical selected `Security` field and only
  reconciles after an accepted rank result;
- ETF applies it to a dynamic sorted unified display projection; and
- membership replacement preserves quote/details and live/session effects
  before it restores selection.

The existing `WatchlistSelection` bounds methods are already the correct pure
shared primitive. A future extraction of a feature-local predicate is eligible
only if a single feature has a complete immutable input/output contract, no App
field/lifecycle dependency, no callback/generic collection framework, and
focused old/new fixture equivalence.

## Future extraction gates

No navigation implementation extraction is authorized until all applicable
fixtures above are executable and passing against a frozen baseline and a
candidate. The proposal must demonstrate:

1. unchanged key/action precedence and App::apply ordering;
2. unchanged `Security` identity-before-index fallback semantics;
3. unchanged request/session/membership/group/stock-detail generation and
   stale acceptance behavior;
4. unchanged worker timeout/error/request payload behavior;
5. unchanged live stop/replace/restart and obsolete-wrapper handling;
6. unchanged selection, focus, group, scroll, and status output; and
7. local rollback that restores only the owner-local extraction.

## Rollback

This phase adds documentation and test-preparation assets only. Rollback is
local: remove this document, its report, the Phase-059/058 references, and the
preparation governance assertion. No runtime, IPC, daemon, wire, persistence,
configuration, or binary rollback is required.
