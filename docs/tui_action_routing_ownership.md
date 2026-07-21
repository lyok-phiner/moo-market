# TUI Action Routing Ownership Audit

## Scope and decision

Phase-056 is an audit/design record. It changes no input mapping, action enum,
App state, feature workflow, IPC operation, daemon behavior, UI behavior,
generation, stale-result rule, worker lifecycle, or renderer.

The action path is deliberately layered:

```text
Crossterm KeyEvent -> input::map_key_event -> Action -> App::apply
    -> existing App feature method / worker dispatch -> App accepted outcome
```

`input.rs` owns physical-key and modal-precedence translation only.
`app_actions.rs` owns one exhaustive `Action` dispatcher and the cross-feature
routing decisions that need the current App page/focus/modal state. Feature
modules retain their workflow-specific state mutation and worker/IPC boundary.
App remains the sole main-thread writer and the only owner that accepts or
rejects asynchronous outcomes.

## Action routing inventory

| Action family | Current owner | Candidate owner | Risk |
|---|---|---|---|
| Key normalization, press filtering, and manual/help/picker/normal precedence | `input.rs::map_key_event` | Remain `input.rs` | Medium: modal precedence changes keys visible to every feature. |
| Process/page escape (`Quit`, `Back`, stock-detail early route) | `app_actions.rs::App::apply` | Remain centralized dispatcher | High: stock-detail origin restoration is page/lifecycle policy. |
| Startup/reload and configured-membership refresh | dispatcher calls `load_initial` / `refresh_membership` | App startup/membership owners; dispatcher remains the entry point | High: startup retry, membership TTL, request IDs, generation and live restart follow-on work. |
| Dashboard status/help/detail toggles | dispatcher plus `app_detail_scroll.rs` / `app_status.rs` | Detail/help action boundary may be routed to those existing owners later | Medium: focus restoration and picker-close ordering are visible UI semantics. |
| Enter/page selection | dispatcher calls stock-detail/group-activation entry points | Remain centralized until page/focus transition matrix is frozen | High: same key routes differently by page, focus, visible group tabs and selected security. |
| Directional/page/home/end navigation | dispatcher plus selection methods and `app_detail_scroll.rs` | Detail scroll is already feature-local; remaining cross-panel router may be a later narrow extraction | Medium/high: picker precedence, rank/ETF selection, visible tabs, detail focus and reset behavior interact. |
| Watchlist focus and panel cycle | dispatcher / `toggle_panel_focus` / visible-group methods | Keep central transition policy | Medium: cycle depends on runtime ETF availability and detail visibility. |
| Picker open/apply/cancel and visible-group activation | dispatcher -> `app_group_picker.rs` | Existing group-picker module | High for activation: it starts generation-fenced worker work; simple modal routing is lower risk. |
| Manual add character/edit/submit/cancel | dispatcher -> `app_manual_add.rs` | Existing manual-add module | Medium/high: submit validates local input then enters mutation workflow; focus restoration is App UI state. |
| Watchlist add/remove mutation | dispatcher -> `watchlist_mutation_for` | Existing mutation feature boundary | High: allocated IDs, membership/connection fences, worker availability, typed transport classification, pending state and status text. |
| Reorder | dispatcher -> `app_reorder.rs` / worker | Existing reorder feature boundary | High: serialized remote mutation, base/target order and rollback/fence acceptance. |
| Rank add | dispatcher -> `add_selected_rank_to_watchlist` | Candidate feature-local rank action only after synchronous IPC/error/reload evidence | High: selected-rank identity, membership test, mutation IPC, reload and status behavior are coupled. |

## Routing versus feature logic

### Routing that belongs in the central dispatcher

The top of `App::apply` must remain central because it establishes the action
precedence contract before a feature sees an action:

1. stock-detail page intercepts `Quit` and `Back` for origin restoration;
2. focused dashboard detail intercepts scroll actions;
3. the exhaustive match then chooses the active page/focus/modal route.

Likewise, `MoveUp`/`MoveDown`, `Enter`, and panel-focus actions are not merely
navigation helpers: their meaning depends on picker state, visible group-tabs,
rank, ETF benchmark, detail focus, selected rows, and page. Splitting them by
line range would duplicate precedence or accidentally reorder state writes.

### Feature logic that is already owner-local

The dispatcher mostly delegates rather than implements feature workflows:

- detail scrolling and detail focus: `app_detail_scroll.rs`;
- picker state, visible-group navigation, activation generation and stale
  completion handling: `app_group_picker.rs`;
- manual input validation, focus restoration, and handoff to mutation:
  `app_manual_add.rs`;
- mutation command identity, typed transport classification, response fence
  validation and worker execution: `watchlist_mutation.rs`, with App outcome
  reconciliation elsewhere;
- reorder command/outcome lifecycle: `app_reorder.rs` and `reorder_worker.rs`;
- rank selection reconciliation/refresh: `app_rank.rs`; and
- stock-detail page/request lifecycle: `app_stock_detail.rs`.

`app_actions.rs` currently contains two feature-heavy routes that are not safe
to move during this audit: `watchlist_mutation_for` and
`add_selected_rank_to_watchlist`. They construct/trigger behavior with
membership, request ID, fence, synchronous IPC/reload, and status coupling.
They should first receive a dedicated compatibility and lifecycle evidence
freeze; moving them merely to shrink the dispatcher would not improve owner
clarity.

## Authority and asynchronous invariants

Actions may trigger a worker or a typed command, but no action handler gives
the TUI upstream authority. The daemon remains authoritative for watchlist and
market state. App remains the main-thread writer for:

- page, focus, selection, modal, scroll and status state;
- startup, group activation, membership, mutation, reorder, stock-detail and
  live-session pending records/generations; and
- acceptance, stale-result discard, rollback/reconciliation and renderer-visible
  presentation updates.

Do not move generation allocation, request IDs, timeout wording, response
validation, mutation fences, worker lifetime, refresh cadence, or stale-result
acceptance into `input.rs`, a generic action utility, renderer, IPC DTO, or
transport layer.

## Future migration classification

| Candidate | Classification | Required evidence before implementation |
|---|---|---|
| Document action matrix and retain dispatcher | Completed by this audit | Documentation/governance only. |
| Private modal-only routing helpers for picker/manual/help actions | **Completed by Phase-057** | `app_modal_routing.rs` classifies existing modal Actions and performs only App-owned modal commits; exact key precedence, picker-close/help order, manual focus restoration, and `App::apply` authority remain unchanged. |
| Private cross-panel navigation router | Requires dedicated migration | Full focus/page/modal transition table plus selection/detail-scroll/group-tab/ETF/rank regression evidence. |
| Move watchlist mutation action logic | High risk / defer | Preserve IDs, membership/connection generations, command payload, typed errors, pending status text, worker lifecycle and fence reconciliation. |
| Move rank-add action logic | High risk / defer | Freeze selected identity, membership check, synchronous IPC response/error text, reload ordering and status behavior. |
| Replace `Action` with feature commands or centralize IDs/IPC in input | Should remain unchanged | Would blur physical input, routing, feature policy, and App writer authority. |
| Modify `ipc_live.rs`, action-triggered refresh/retry semantics, or daemon command behavior | Out of scope | Requires separate live/lifecycle or IPC phase. |

## Phase-068 remaining non-modal evidence gate

Phase-068 completes the post-fixture inventory of every remaining non-modal
family: process/page escape, reload/membership refresh, display toggles,
Enter, directional/page navigation, focus, mutation, reorder, and rank add.
It authorizes no movement. The central precedence dispatcher remains the final
App commit point; feature methods retain their existing workflows. A future
candidate must meet the explicit Action-level matrix, Stock Detail,
group/membership, mutation/reorder/rank-add, owner-proof, before/after, and
local rollback gates in `tui_remaining_action_routing_evidence_gate.md`.

In particular, current detail-scroll fallthrough is behavior: it can mutate
scroll and still continue normal dashboard routing. No extraction may treat it
as consumption or change it incidentally. No command bus, generic workflow
engine, navigation framework, App facade, or state container is authorized.

Phase-069 makes the evidence gate a maintenance baseline in
`tui_action_routing_maintenance_baseline.md`. It records protected behavior,
current regression coverage/gaps, ownership-drift rejection, and the required
review for any new Action or routing change. The baseline authorizes no action
routing extraction.

## Verification and rollback

A future action extraction must preserve every `Action` variant, modal
precedence, exact key mapping, action return/quit behavior, page/focus
transitions, status text/order, worker dispatch, request/fence/generation
semantics, and stale-result handling. It must move focused tests with the
responsibility, pass TUI architecture/state/IPC governance and full regression,
and retain an independently reversible change.

### Phase-057 controlled modal extraction

Phase-057 implemented the narrowly approved boundary in private
`app_modal_routing.rs`. `modal_route(&Action)` is pure: it recognizes only
help, picker, and manual-input Actions. `App::commit_modal_route` retains the
main-thread commits and delegates to the existing picker/manual feature methods.
`App::apply` still performs stock-detail and detail-scroll precedence before it
consults the helper, then retains its exhaustive non-modal action match.

The extraction does not map physical keys, create a generic command framework,
change picker/help ordering, alter manual-input focus restoration, allocate IDs,
start/stop workers, issue IPC, or accept/discard stale outcomes. It rolls back
locally by restoring the modal arms in `app_actions.rs`.

The original audit record itself rolls back locally by removing this document
and its audit guard; it has no wire, daemon, or binary rollback.
