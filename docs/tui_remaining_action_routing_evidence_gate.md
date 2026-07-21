# TUI Remaining Action Routing Evidence Gate

## Scope and decision

Phase-068 audits the remaining **non-modal** `Action` routing surface after
Phases 056–057 isolated only the pure modal classifier and Phases 058–067
established navigation/lifecycle deferrals. It changes no key mapping, action
variant, App field, routing order, worker, IPC request, daemon behavior,
renderer, or UI behavior.

**Decision: no remaining non-modal action family is authorized for extraction.**
`App::apply` remains the central precedence and final main-thread commit point.
Existing feature methods remain the appropriate owners for feature-local work,
but the remaining routes each depend on at least one central page/focus/modal
choice, App-owned state commit, request/fence/generation rule, worker lifecycle,
or remote-result/reload ordering. Moving code to reduce `app_actions.rs` would
be representation churn until the evidence gate below is met.

The retained action direction is:

```text
KeyEvent -> input::map_key_event -> Action -> App::apply precedence
       -> existing feature method / worker or IPC operation
       -> immutable outcome -> App acceptance and presentation commit
```

`input.rs` continues to own physical-key translation and modal precedence.
`app_modal_routing.rs` remains the sole approved routing helper: it classifies
modal actions only, while App commits its effects. This phase introduces no
command bus, event abstraction, generic workflow engine, navigation framework,
App facade, or state container.

## Precedence and routing boundary

The order at the top of `App::apply` is a compatibility contract, not a
stylistic dispatch detail:

1. Stock Detail page intercepts `Quit`/`Back` for origin restoration, then
   rejects dashboard routing while that page is active.
2. Focused dashboard detail invokes `apply_detail_scroll_action`. Its current
   handler may mutate scroll **and returns `false`**, so normal dashboard
   routing continues; Phase-061 records the resulting selection movement.
3. `modal_route` classifies help/picker/manual actions and App commits the
   existing picker/help/manual policy.
4. The exhaustive non-modal match chooses quit/reload/refresh, dashboard
   navigation, focus, mutation, reorder, rank add, or feature entry.

No future extraction may reorder those gates, reinterpret detail-scroll
fallthrough as consumption, remap physical keys, or bypass the existing App
feature/worker boundary.

## Remaining action-family matrix

| Action family / variants | Current routing and workflow owners | Page, modal, focus, and state dependencies | Generation/fence/worker/lifecycle dependencies | Extraction risk and decision |
|---|---|---|---|---|
| Process/page escape: `Quit`, `Back` | `App::apply` early Stock Detail gate; `app_stock_detail.rs` restoration; normal match otherwise | `TuiPage`, origin variant, source focus/group/selection/index/detail scroll; modal mapping happened before Action | Stock-detail request and connection generations determine late event rejection after exit | **Critical / keep central page gate plus feature owner.** No generic back route. Requires all Stock Detail outcome/origin fixtures before even considering a local change. |
| Reload: `Reload` | `App::apply` resets retry fields then `load_initial` | startup state, first-frame/current model/status presentation | startup generation, worker replacement, retry schedule, later startup event acceptance | **High / keep centralized.** Routing and startup lifecycle are inseparable; no startup command framework. |
| Membership refresh: `RefreshConfiguredMembership` | `App::apply` -> `app_membership.rs::refresh_membership`, status publication | current membership/pending state and user-visible status | pending request, TTL, membership/connection generation, ordered request exchange, result may replace model/live session | **High / keep feature workflow with central entry.** Current duplicate-pending status is compatibility behavior; complete membership/live scripts required. |
| Status visibility: `ToggleStatus` | direct App commit in `apply` | `show_status`; renderer layout/diagnostics visibility | no remote fence, but affects current presentation layout | **Safe maintenance only, not an extraction target.** A one-line branch does not establish an independent owner or justify a UI-state helper. |
| Detail visibility: `ToggleDetail` | `apply` -> `app_detail_scroll.rs::open_detail_panel` | current focus, detail state/scroll/viewport and dashboard rendering | interacts with the detail-scroll precedence gate and restoration/clamping | **Requires matrix evidence / retain.** Feature method is already local; central action order remains. |
| Entry: `Enter` | central context choice -> visible group activation or stock-detail feature | panel focus, Watchlist group/symbol subfocus, current Watchlist/Rank/ETF selection, page | group activation generation/coalescing/worker; Stock Detail request/connection generation and origin lifecycle | **Critical / keep central.** The same Action crosses two lifecycle owners; no shared Enter router. |
| Vertical selection: `MoveUp`, `MoveDown` | central choice -> picker cursor, rank, ETF, or WatchlistContext + detail scroll reset | picker modal state, focus, group/symbol subfocus, current row/rank/ETF projection, detail focus early gate | rank accepted result identity; ETF dynamic projection; Watchlist model replacement/selection reconciliation | **High / requires complete matrix.** Existing destination owners are distinct; no generic navigation command. |
| Horizontal group tabs: `MoveLeft`, `MoveRight` | `apply` -> `app_group_picker.rs::move_visible_group` only while group subfocus | Watchlist focus and visible group subfocus, group cursor/scroll/viewport | later `Enter` can begin/reuse a generation-fenced activation; viewport `Cell` observation supports scroll reconciliation | **Medium/high / retain current split.** Could be considered only as part of a proven group-tab family with activation and viewport fixtures; not independently movable now. |
| Page/home/end: `MovePageUp`, `MovePageDown`, `MoveFirst`, `MoveLast` | central helpers in `app_actions.rs`; delegate rank/ETF or WatchlistContext | picker state, focus, row/rank/ETF length, detail-scroll reset | rank selection must reflect accepted result; ETF projection is current sorted data; model replacement changes bounds | **High / no extraction.** A helper would still own cross-panel policy and current fallthrough semantics. |
| Panel cycle/direct focus: `TogglePanelFocus`, `FocusWatchlistPanel`, `FocusRankPanel` | central `apply`, `toggle_panel_focus`, visible-group feature | focus, ETF availability, detail visibility, Watchlist subfocus | selected source/panel later changes Stock Detail entry and workflow behavior | **High / keep centralized.** Runtime data-dependent focus graph is not an independent feature owner. |
| Watchlist mutation entry: `AddSelectedSymbolToWatchlist`, `RemoveSelectedSymbolFromWatchlist` | central symbols-subfocus gate -> `watchlist_mutation`/`watchlist_mutation_for` | visible symbols versus groups, selected canonical security, current custom group, current status | membership mutation group, request ID allocation, membership/connection fences, pending record, worker dispatch/outcome reconciliation | **Critical / defer.** Do not move request construction, IDs, pending/status text, or fence meaning to a generic mutation/action layer. |
| Reorder: `ReorderUp`, `ReorderDown` | `apply` -> `app_reorder.rs` | selected Watchlist row, current/base display order, status | serialized worker, pending ID, membership/connection fence, optimistic rollback/confirm and result drain | **Critical / keep feature owner.** Action arm is already minimal; no cleanup target. |
| Rank add: `AddSelectedRankToWatchlist` | `apply` -> `add_selected_rank_to_watchlist` in `app_actions.rs` | PeriodRank focus, selected canonical rank security, selected custom group, membership check, status | synchronous typed IPC, exact error/status strings, reload-for-group ordering and live replacement effects | **Critical / defer.** It is feature-heavy but not independently movable without dedicated selected-identity/IPC/error/reload/live evidence. |
| Modal variants: help/picker/manual actions | `input.rs`; pure `app_modal_routing.rs`; picker/manual feature methods | modal precedence, picker close/help ordering, manual focus restore | picker apply may start group activation; manual submit enters mutation workflow | **Completed boundary; do not expand.** Remain outside this non-modal gate. |

## Routing versus workflow findings

The remaining action code does not create a general “routing layer” separate
from workflow policy. It contains three different roles which must remain
visible:

| Role | Current owner | Why it cannot be generalized now |
|---|---|---|
| Physical key and modal filtering | `input.rs` | Key precedence determines which `Action` exists at all. Mapping cannot issue IPC, own UI state, or normalize feature commands. |
| Context selection and final App commit | `App::apply` | Page/detail/modal/focus/subfocus precedence and current UI writes must occur in one main-thread owner. |
| Feature operation and immutable outcome production | existing `app_*` methods, workers, and IPC facades | Each has feature-specific request IDs, timeout text, response validation, generations/fences, remote authority, reload/live effects, or selection reconciliation. |

The seemingly mixed routes are intentional coupling points, not proof for a
new module:

- `Enter` chooses between group activation and Stock Detail from current focus
  and subfocus; their workflows have different worker lifetimes.
- navigation chooses picker/rank/ETF/watchlist behavior from current context;
  the state primitives are shared but their accepted-data reconciliation is
  not.
- watchlist mutation and rank add construct remote work, pending/status output,
  and later reconciliation with different fence and reload contracts.
- detail-scroll is a documented exceptional fallthrough: mutation alone does
  not imply routing consumption.

## Executable evidence gate

A future proposal may proceed only after it freezes the current baseline and
satisfies **all applicable** items below. Completing the list does not itself
authorize extraction: the proposal must still prove one existing feature owner
can own the selected non-modal family without leaking App authority.

| Gate | Required evidence | Acceptance / rejection rule |
|---|---|---|
| Action mapping and precedence | Exhaustive `Action`-level matrix for page × modal × panel × subfocus, linked to existing `input.rs` key precedence tests; include no-action cases and `Quit` return behavior | Reject if a candidate remaps keys, bypasses modal classification, changes early-gate order, or changes detail-scroll fallthrough. |
| Navigation families | Executable Watchlist symbols/groups, picker, Rank, ETF, detail-focus, page/home/end, focus-cycle/direct-focus scenarios with model replacement/reorder/empty bounds | Reject if selection, scroll reset, focus, or current projection behavior differs. |
| Stock Detail | Current successful response, same-generation wrong-security response, repeated open/close, all Watchlist/Rank/ETF removal and index-fallback cases, connection-generation cases | Reject if page/origin restoration, identity-before-index fallback, or late-result acceptance changes. |
| Group activation and membership | Current success, remote error, timeout with exact text, dispatch failure, stale success/error, exact request ID/payload, coalescing/reuse, live stop/clear/replace/restart ordering; membership replacement while pending | Reject if current group/model/pending/inflight/status/live wrapper/selection behavior differs or a worker/App seam is bypassed. |
| Mutation, reorder, and rank add | Selected-security/group preconditions, request IDs/payloads, pending status/error text, worker dispatch failure, membership/connection fences, outcome reconciliation; rank synchronous IPC success/error/reload/live ordering | Reject if daemon authority, request/fence semantics, ordering, status text, or optimistic/reload behavior changes. |
| Owner proof | Candidate family has one already-existing private feature owner, immutable input/output boundary, no App field move, no request/fence/lifecycle/selection/render authority leak, and no cross-feature dispatch | Reject any candidate requiring an `AppView`, generic router, command bus, shared workflow engine, generic outcome envelope, or new state container. |
| Before/after equivalence and rollback | Run baseline and candidate fixtures with identical observations; preserve public Action/method paths; record local reversal | Reject if rollback requires IPC/daemon/wire/persistence migration or unrelated feature movement. |

### Minimum fixture placement

Use existing production owners and private `#[cfg(test)]` channel helpers only
where Phase-061 already permits them. A fixture must drive `Action` and the
existing worker/outcome boundary where feasible; it must not call a proposed
helper directly, synthesize an App commit, add a production runtime fixture
seam, or replace actual one-shot/live transport behavior.

Keep evidence near its owner:

- physical mapping/modal precedence in `input.rs` tests;
- cross-panel Action outcomes in `app_transition_tests.rs` and focused feature
  test modules;
- stock-detail channel outcomes in the existing private stock-detail test
  support;
- group/membership scripts through the existing worker/connection boundary;
- mutation/reorder and rank-add request/outcome scripts at their current
  feature/worker owners; and
- live replacement and stale wrapper cases in live lifecycle tests.

## Phase-069 maintenance baseline

Phase-069 converts this evidence gate into a durable maintenance baseline in
`tui_action_routing_maintenance_baseline.md`. It freezes precedence, no-action,
quit/back, modal, detail-scroll fallthrough, navigation, mutation/reorder, and
rank-add behavior; maps existing regression evidence and known gaps; and
identifies ownership-drift patterns. It authorizes no extraction. The central
non-modal dispatcher and current feature/workflow boundaries remain the
baseline until all applicable gates and an independent owner proof are met.

## Candidate disposition and rollback

| Candidate | Current disposition | Future rollback if independently approved |
|---|---|---|
| Central `App::apply` precedence | Keep centralized | Restore only the affected action arm after running the complete frozen matrix. |
| Cross-panel navigation router | Rejected | No implementation authorized. |
| Generic command bus/workflow/event engine | Rejected | No implementation authorized. |
| Watchlist mutation/reorder routing extraction | Critical defer | Restore owner-local arm/feature call; retain worker protocol and outcome tests. |
| Rank-add route movement | Critical defer | Restore current method/arm; retain synchronous IPC/reload/status evidence. |
| Existing feature-local pure predicate | Requires independent proof | Restore that predicate to its current feature module; no shared collection/generic callback framework. |

This phase is documentation/governance only. Local rollback removes this gate,
its report, roadmap/registry/ownership notes, and governance assertion. No
runtime, IPC, daemon, wire, persistence, configuration, or binary rollback is
required.
