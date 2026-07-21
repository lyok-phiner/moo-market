# TUI High-Risk Navigation Deferral Review

## Scope and decision

Phase-059 is an audit/design review of the lifecycle-coupled navigation areas
left deferred by Phase-058. It changes no runtime behavior, page/focus/selection
state, worker, IPC request, daemon behavior, generation/fence, stale-result
policy, renderer, or UI output.

**Decision: no additional implementation extraction is safe now.** The
reviewed transitions each combine a visible navigation commit with pending
records, worker/session replacement, canonical-identity restoration, or
accepted-result freshness/fence policy. Extracting a descriptor or helper now
would either duplicate App authority or hide a lifecycle boundary without
reducing coupling.

The invariant remains:

```text
Action -> App main-thread transition commit -> feature worker/typed IPC
       -> App identity/generation/fence acceptance -> presentation update
```

The daemon remains authoritative for remote watchlist and market state. App is
the only TUI main-thread writer and the only owner that commits or rejects
lifecycle-coupled transition outcomes.

## Transition dependency mapping

| High-risk transition | Trigger / current owner | State dependencies | Worker / generation dependencies | Stale-result and restoration implications | Rollback complexity |
|---|---|---|---|---|---|
| Enter Stock Detail | `Action::Enter` gated centrally in `App::apply`; entry in `app_stock_detail.rs` | `TuiPage`, `MainPanelFocus`, selected Watchlist/Rank/ETF value, group, detail scroll, daemon status | increments `stock_detail_generation`; records active daemon connection generation; starts stock-detail worker | completion is accepted only for current Stock Detail page, matching request generation and canonical `Security`, with compatible connection generation | High: restore page gate, origin construction, worker start, and acceptance as one unit. |
| Exit Stock Detail | central `Quit`/`Back` precedence; restoration in `app_stock_detail.rs` | `StockDetailOrigin`, page/focus, current rows/rank/ETF projection, group, watchlist selection, scroll | in-flight worker can still publish, but App rejects once page/state no longer matches | restores source by full `Security` first; falls back to saved logical index only when source data changed; clamps scroll | High: changing only restoration calculation can silently alter identity/fallback or stale worker behavior. |
| Visible-group activation dispatch | `Action::Enter` on Watchlist group tabs -> `app_group_picker.rs` | visible group cursor/list/scroll, current group, activation error/pending/inflight map | coalesces existing group generation or increments `group_activation_generation`; starts one-shot worker with generation as request ID | current response requires matching generation *and* pending group; old/reused group responses are dropped; selected group is optimistically displayed during pending state | High: dispatch, coalescing, pending state, and acceptance form one transaction. |
| Group activation successful/error application | `drain_group_activation` -> `apply_group_activation_view/error` in App reload path | daemon status, watchlist model, selection, group, price flash, live session, status | accepted view stops old live wrapper, clears flash, replaces pending model, then restarts live session | stale response is discarded before model/liveness changes; success must preserve ordering of stop/replace/restart; error is presentation-only | High: extracting a model transition alone risks changing live replacement or selection behavior. |
| Membership refresh/reconnect/mutation reconciliation | action/startup/live/mutation paths -> `app_membership.rs` and `app_membership_rows.rs` | membership state/snapshot, current model, selection, current group, price flash, RS state | pending request ID; daemon epoch/membership generation/connection generation; may queue mutation refresh; may restart live session | lower generation within same epoch is ignored; merge retains quote rows by canonical `Security` and restores selected symbol by identity | Critical coupling: membership is a convergence point for navigation, live state, and mutation outcomes. |
| Watchlist reorder navigation-like transition | `ReorderUp/Down` -> `app_reorder.rs` | Watchlist focus, selected security/index, rows/details, detail scroll | request/mutation IDs, base membership and connection generations, serialized worker | optimistic order commits before worker; stale completion ignored; mismatch/error reconciles remote/base order and reselects canonical security | High: not a pure navigation change; remote mutation and rollback authority are inseparable. |
| Cross-panel navigation and focus cycle | `Move*`, `TogglePanelFocus`, `FocusWatchlistPanel`, `FocusRankPanel` in central dispatcher | page, `MainPanelFocus`, visible group subfocus, picker modal, detail visibility, row/rank/ETF availability, selections/scroll | no direct worker for ordinary movement, but `Enter` into groups/details crosses worker lifecycle | rank preserves `Security` across accepted reorder; ETF clamps dynamic sorted projection; Watchlist movement resets detail scroll; group tabs keep independent cursor | Medium/high: simple-looking actions have page/panel/subfocus-dependent meanings. |
| Live/session-driven replacement after navigation | App reload/group/membership methods -> `stop_live_updates` / `restart_live_updates_for_current_model` | current model, live wrapper, data integrity, flash, RS plan, membership | App-owned `live_session_generation`; old wrapper Drop stop/join; immutable new-session input | obsolete wrapper generation is not drained; events have no new general timestamp rejection rule | Critical: Phase-051 explicitly defers live extraction; navigation work must not alter session ordering. |

## Candidate assessment

### Rejected now: immutable transition descriptors

A generic `NavigationTransition` descriptor is not a safe reduction today. To
be useful it would have to carry mutable/temporal facts such as page origin,
current projection identities, selection fallback index, group pending state,
request/session generation, connection generation, and whether live updates
must be stopped/restarted. That would relocate App-owned authority into a new
state-machine-shaped type while leaving commits distributed across features.
It is a representation change without a proven independent owner.

### Rejected now: shared selection identity helper

The repeated broad idea is “restore selection by `Security`, else clamp saved
index.” Its actual contracts differ:

- Watchlist restoration also restores group and detail scroll and reads current
  model rows;
- rank restoration maintains both selected canonical security and index under
  accepted result ordering;
- ETF restoration selects against a dynamic sorted projection; and
- membership merge preserves live rows/quotes before it restores selection.

A common helper would either erase these distinctions or require generic
callbacks/state access, creating an unowned navigation utility. Keep identity
reconciliation where its model/lifecycle invariant is known.

### Rejected now: group activation transition helper

The group activation worker already has a narrow owner for request construction,
timeout, response conversion and one-shot exchange. App owns coalescing,
generation reuse, pending/inflight maps, stale response rejection, model
replacement, and live restart. A helper that spans both would bridge transport
and App state policy; a helper limited to one side would not improve the current
boundary. Retain it.

### Rejected now: Stock Detail page-transition helper

Stock-detail entry/exit should remain in its feature module under the central
page precedence gate. The origin is not a passive navigation value: it contains
identity and restoration data, while entry starts a request-generation-fenced
worker and exit changes the acceptance predicate for pending events. Do not
extract before an evidence freeze covers worker scheduling, cancellation,
connection-generation behavior, and every origin fallback.

## Narrow future evidence candidates

No source movement is authorized by this review. The only safe next steps are
evidence-first, independently revertible preparations:

| Candidate | Status | Required evidence before an implementation decision |
|---|---|---|
| Stock Detail scripted transition fixtures | Safe evidence-only preparation | Enter from Watchlist/Rank/ETF; origin identity-first and index fallback; group/scroll restoration; exit before worker response; connection generation mismatch; repeated open/close. |
| Group activation scripted transition fixtures | Safe evidence-only preparation | duplicate same-group coalescing, new-group supersession, reused in-flight generation, worker dispatch failure, timeout/error, stale success/error, exact stop/replace/restart order. |
| Cross-panel transition table executable fixture | Safe evidence-only preparation | all page × modal × panel × subfocus contexts for directional/page/home/end/Tab/w/m/Enter; no mutation or worker behavior change. |
| Local pure reconciliation predicate inside a single feature | Requires remeasurement | Must have a complete feature-local input/output contract, no App field access, no lifecycle decision, no shared “navigation” abstraction, and unchanged tests moved with it. |
| General navigation state machine/router | High risk / defer | Requires a complete behavioral transition model, all lifecycle fixtures above, explicit App writer preservation, and a dedicated phase. |
| Live/session extraction or one-shot/live unification | High risk / defer | Blocked by Phase-051 handshake/interleaving/cancellation/reconnect evidence and must remain separate from navigation work. |

## Architecture preservation requirements

Any future implementation must retain all of the following:

1. `App::apply` page/detail/modal precedence and final App state commits;
2. App-owned request/session/membership/group/stock-detail generation and
   pending/fence checks;
3. existing worker ownership and typed IPC boundaries;
4. full `Security` identity before index fallback for source restoration;
5. group activation coalescing and stale-response rejection;
6. membership/live replacement ordering and obsolete-live-wrapper rejection;
7. rank/ETF/watchlist selection-specific reconciliation semantics; and
8. no new event freshness/reordering or daemon/IPC behavior as an extraction
   side effect.

## Rollback

### Phase-060 transition-fixture preparation

Phase-060 prepared the pre-change scripted Stock Detail, group activation, and
cross-panel compatibility matrices in `docs/tui_transition_fixture_matrix.md`.
Phase-061 made the owner-local Stock Detail origin/identity/fallback/late-event
and group-activation coalescing/supersession/reuse/stale-outcome baseline cases
executable through private `#[cfg(test)]` worker-channel helpers. No production
fixture seam or source extraction was introduced. Phase-062 reassesses this
evidence in `docs/tui_post_fixture_navigation_reassessment.md` and confirms no
independent high-risk navigation extraction owner is proven. The Security-first
index-fallback concept remains feature-local and unextracted.

This review is documentation and governance only. Its rollback is local:
remove this document, its report, the Phase-058 ownership note, and its audit
guard. No runtime, IPC, daemon, wire, persistence, configuration, or binary
rollback is required.
