# TUI Action Routing Maintenance and Regression Baseline

## Scope and decision

Phase-069 converts the Phase-068 non-modal routing evidence gate into a
maintenance baseline. It changes no `Action`, key mapping, `App::apply` arm,
state owner, worker, IPC/daemon behavior, event order, renderer, or UI output.

**Decision: retain `App::apply` as the single central non-modal precedence and
main-thread commit baseline.** The only completed routing extraction remains
Phase-057's private modal classifier. No remaining action family is authorized
for movement, and no command bus, workflow engine, navigation framework,
event abstraction, App facade, or state container is an approved maintenance
substitute.

## Frozen behavior baseline

| Protected behavior | Current baseline owner/path | Required maintenance rule |
|---|---|---|
| Physical keys and no-action cases | `input::map_key_event` | Preserve press filtering and manual > help > picker > normal key precedence. A suppressed key remains `None`; key mapping does not issue IPC or mutate App. |
| Modal actions | `input.rs` -> `app_modal_routing.rs` -> App picker/manual methods | Preserve pure modal classification, picker-close/help order, manual-input focus restoration, and existing feature handoff. Do not expand the helper into non-modal routing. |
| Stock Detail page precedence | first gate in `App::apply` -> `restore_stock_detail_origin` | On Stock Detail, only `Quit`/`Back` restore origin; all dashboard action routing remains blocked. Late worker outcome acceptance remains page/request/security/connection-generation fenced. |
| Dashboard detail-scroll fallthrough | second `App::apply` gate -> `apply_detail_scroll_action` | Preserve actual behavior: detail scrolling may mutate scroll and return `false`; normal dashboard selection routing then continues. Mutation is not action consumption. |
| Quit and Back outside Stock Detail | exhaustive non-modal match | Preserve `Quit -> true` and `Back -> false`; modal key mapping and Stock Detail early behavior remain prior gates. |
| Reload and membership refresh | `apply` -> startup/membership owners | Preserve retry reset/startup generation behavior, duplicate-pending membership status, request/TTL/fence semantics, and later model/live replacement ownership. |
| Dashboard navigation | `apply` plus WatchlistContext/rank/ETF/group feature methods | Preserve focus/subfocus-dependent destination, selection bounds, current projection use, detail-scroll reset/fallthrough, and identity reconciliation. |
| Panel/direct focus | `apply`, `toggle_panel_focus`, visible-group feature | Preserve runtime ETF availability/detail visibility branches and Watchlist group/symbol subfocus behavior. |
| Enter | central `apply` context choice | Preserve group-tab Enter -> generation-fenced activation and Watchlist/Rank/ETF Enter -> Stock Detail. Do not make a generic Enter/navigation router. |
| Mutation and reorder entry | `apply` -> existing mutation/reorder owners | Preserve symbols-subfocus gate, selected security/group prerequisites, IDs, pending/status text, worker dispatch, daemon authority, fence acceptance, optimistic/reload reconciliation. |
| Rank add | `apply` -> `add_selected_rank_to_watchlist` | Preserve rank focus/identity/group/member checks, synchronous IPC error/success strings, reload-for-group ordering, and live effects. |

## Regression coverage ledger

| Baseline area | Existing evidence | What it protects | Known gap; no implementation authorization |
|---|---|---|---|
| Key/no-action/modal precedence | `input.rs` unit tests; manual/help/picker tests; Phase-057 governance | press-only mapping, normal mappings, manual shortcut suppression, picker/help precedence, modal classification | Full physical-key × modal table and all no-action combinations remain required before routing movement. |
| Quit/status/help presentation | `app_status_help_tests.rs` | `ToggleStatus` return/value, normal `Quit -> true`, help/picker ordering, loaded/group/selection preservation | Back outside Stock Detail and all modal/page return combinations lack one consolidated Action baseline fixture. |
| Detail rendering/scroll/fallthrough | `phase376_detail_panel_render_tests.rs`, `phase377_detail_panel_scrolling_tests.rs`, Phase-061 cross-panel fixture | detail toggle/focus, vertical/page/home/end bounds, viewport behavior, documented scroll mutation plus continued dashboard selection | Preserve actual fallthrough in every future matrix; no complete page × modal × panel × subfocus action table exists. |
| Watchlist/group navigation | `app_group_picker_tests.rs`, Phase-061 fixture | independent group/symbol cursor, left/right behavior, coalescing/supersession/reuse/stale group predicate | Current activation success/error/timeout/dispatch/exact request/live replacement order is not fully scripted. |
| Rank/ETF/focus | `app_rank_tests.rs`, transition fixture, panel/detail tests | rank identity reconciliation, ETF origin return, focus transitions, selected rank add rejection | Full Rank/ETF page/home/end/empty/replacement Action matrix and rank-add IPC/reload/live equivalence remain missing. |
| Stock Detail lifecycle | `app_transition_tests.rs`, stock-detail tests, private test support | Watchlist identity/fallback, Rank/ETF origin identity, exit-before-event, superseded and connection mismatch rejection | Current success, same-generation wrong security, repeated open/close, Rank/ETF removal fallback cases remain missing. |
| Membership/live replacement | membership/live lifecycle tests and Phase-061 membership path | membership result application, quote preservation, selection and live ownership boundaries | Pending transition plus membership replacement, exact current group activation live order, and timeout/dispatch scripts remain missing. |
| Mutation/reorder | mutation unit tests, reorder feature/worker behavior, architecture guards | transport classification/response validation; reorder pending/fence/optimistic reconcile implementation | Action-driven request ID/payload/status/dispatch failure/outcome equivalence has not been frozen as a cross-routing fixture. |

The gaps are evidence obligations, not invitations to add production test seams,
change behavior, weaken tests, or extract code.

## Ownership-drift detection

| Drift pattern | Why it violates the baseline | Required response |
|---|---|---|
| Feature workflow, IPC request construction, or outcome acceptance added directly to a new generic `apply` helper | Hides feature-specific request IDs, timeout/error text, fences, reload/live ordering, and App writer authority | Reject unless a dedicated phase proves one existing feature owner and preserves all baseline fixtures. |
| App commit, generation/fence check, or lifecycle policy moved into a worker/transport/input/renderer | Violates immutable worker outcomes, App single-writer acceptance, or renderer/input boundaries | Reject; restore the decision to App/feature owner. |
| Duplicate action router, alternate App view, or action-to-command abstraction | Creates competing precedence/state models and risks different behavior by entry path | Reject; retain `input -> Action -> App::apply` and the modal-only helper. |
| Hidden lifecycle work in a utility, callback, background task, or generic outcome consumer | Can reorder request, stale-result, stop/replace/restart, or status behavior without an identifiable owner | Reject or make the current owner and lifecycle contract explicit in a separately approved phase. |
| New non-modal action arm added without matrix/owner review | A new `Action` changes central compatibility surface and may bypass page/modal/focus gates | Update the Phase-068 matrix, this baseline, key mapping tests, owner/evidence ledger, and governance before implementation. |
| Removing “unused” public App/action paths | Repository non-use does not prove external compatibility absence | Follow Phase-052 public-surface evidence; do not use routing maintenance as cleanup authority. |

## Maintenance rules and future gate

Safe maintenance is limited to behavior-preserving local fixes within the
existing owner, accompanied by focused tests for the affected baseline row and
all relevant governance. It does not permit action-family movement.

Any future routing change—whether described as refactoring, cleanup, or
extraction—must first meet Phase-068's applicable evidence gates: complete
Action mapping/precedence and navigation matrices; Stock Detail; group/
membership; mutation/reorder/rank-add; one-existing-owner proof; baseline versus
candidate equivalence; and local rollback. It must additionally preserve:

1. exact `Action` variants and existing `App::apply` API;
2. `input.rs` modal/key precedence and no-action behavior;
3. Stock Detail early gate, detail-scroll fallthrough, and quit/back returns;
4. request IDs, timeout/error/status text, response validation, pending state,
   generations/fences, daemon authority, and live/reload ordering; and
5. App as the sole main-thread presentation/UI writer.

Completing evidence does not automatically authorize movement. A proposal that
requires a command bus, workflow engine, navigation framework, event system,
App facade, state container, generic outcome envelope, or shared lifecycle
manager is rejected.

## Roadmap disposition and rollback

Completed safe TUI improvements are bounded presentation model/layout,
modal-only routing, test-only transition evidence, and the private frozen getter
implementation split. Action routing remains a deliberately centralized
compatibility boundary; live/session, high-risk navigation, and event-loop work
remain independently deferred.

Phase-070 begins a separate UI optimization roadmap. It may improve renderer,
theme, layout, label, and presentation discoverability only after deterministic
visual evidence; it does not loosen this baseline. UI work must preserve
physical-key/no-action/modal precedence, Stock Detail and detail-scroll
behavior, mutation/reorder/rank-add ownership, and `App::apply` as final
non-modal commit authority. It cannot introduce a command palette, router,
workflow engine, facade, or state container.

This is documentation/governance only. Rollback removes this baseline, linked
roadmap/registry/action-ownership notes, report, and governance assertion. No
runtime, IPC, daemon, wire, persistence, configuration, or binary rollback is
required.
