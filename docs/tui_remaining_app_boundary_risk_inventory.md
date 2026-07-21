# TUI Remaining App-Boundary Risk Inventory

## Scope and final decision

Phase-067 is the post-Phase-066 inventory of remaining TUI `App` boundary
risks. It is audit-only: no runtime code, App field, ownership, event-loop
order, IPC, daemon behavior, renderer behavior, or UI behavior changes.

**Decision: no further App-boundary extraction is currently justified.**
Phases 063–066 completed the only evidence-backed lower-risk improvement: a
private, declaration-location-only grouping of frozen generic observational
getters in `app_accessors.rs`, with unchanged inherent `App` paths. All
remaining material App work either combines several state-owner/lifecycle
boundaries or lacks the required transition/session evidence. App remains the
sole main-thread presentation/UI writer; the daemon remains business and remote
state authority.

Rejected without a separately approved and evidenced design:

- an `App` facade, `AppView`, or snapshot/state-container layer;
- generic event bus, event queue, outcome envelope, or workflow engine;
- generic transition/navigation framework or shared lifecycle manager; and
- moving renderer coordination, worker acceptance, generations, or scheduling
  behind an abstraction that changes their current owner or order.

## Completed App-boundary improvements

| Phase | Completed bounded change | Preserved boundary |
|---|---|---|
| 053 | Ownership/state audit and feature-local App sibling map | App stayed state root and sole writer. |
| 054–055 | Presentation model-family and pure renderer-layout extractions | No App state/renderer lifecycle authority moved. |
| 056–057 | Action ownership audit and narrow modal-route classifier | `App::apply` remains exhaustive precedence/commit authority. |
| 058–062 | Navigation/lifecycle audit, deferral, fixture matrix, executable fixtures, and reassessment | High-risk navigation/lifecycle owners remain unchanged. |
| 063 | App state, worker acceptance, and event-loop trace audit | `App::run` remains composition-loop owner. |
| 064–066 | Getter candidate design, private `app_accessors.rs` implementation, and consumer validation | Existing `app.method()` paths and `&App` renderer input retained; no new view/container. |

## Remaining coupling inventory

| Responsibility | Current owner | Coupling that prevents a local move | Classification and future decision |
|---|---|---|---|
| First frame, startup scheduling, pre-render drains, draw, poll/action, post-poll live drain, due refreshes | `App::run` in `app.rs` | Exact ordering controls first-frame timing, accepted values before draw, input responsiveness, live cadence, and refresh timing. Drains depend on current pending/generation fields. | **Keep centralized / high-risk defer.** Freeze scripted trace for every loop branch, generation-acceptance effect, and hot-path performance before reconsidering `app_event_loop.rs`. |
| Physical input to state commit | `input.rs` plus `App::apply` in `app_actions.rs` | Key/modal precedence, Stock Detail page precedence, detail-scroll fallthrough, focus/page/modal state, and status/mutation routing share the final commit. | **Requires additional fixtures.** Phase-068 records the complete non-modal family/evidence gate. Retain central dispatcher; only an existing non-modal feature owner with no request/fence/lifecycle/selection leak can be reconsidered after all applicable executable cases and owner proof. |
| Stock Detail entry, exit/origin restoration, and result acceptance | `app_actions.rs` + `app_stock_detail.rs` | Page predicate, canonical `Security` identity then index fallback, detail scroll, request and connection generation, worker event drain, and source focus restoration form one transition. | **Keep centralized/feature-local / critical defer.** Need successful/wrong-security/repeated open-close/all-origin fallback fixtures beyond current baseline before any move. |
| Group activation and membership replacement | `app_group_picker.rs`, `app_membership.rs`, `app_reload.rs`, `group_activation.rs`, `membership_refresh.rs` | Request/group/generation coalescing, TTL/pending state, selected model replacement, selection reconciliation, and stop/replace/restart live ordering are coupled. | **Requires additional fixtures.** Need current success/error/timeout/dispatch-failure/stale-success/exact-request/live-replacement evidence. No shared group workflow. |
| Mutation and reorder outcome reconciliation | `app_actions.rs`, `app_reorder.rs`, `app_status.rs`, mutation/reorder workers | Daemon-authoritative remote result, optimistic order, pending ID/fences, membership context, rollback/confirm status, and live/membership replacement interact. | **Keep current owners / high risk.** A generic command/result consumer would hide feature-specific fence semantics. |
| Persistent live session and live event application | `ipc_live.rs` transport/session; `app_live.rs` App application | Handshake/ensure order, reconnect/cancellation/drop-join, wrapper generation, event/response interleaving, diagnostics/integrity, model/core/ETF/RS/cache application, and recovery status are ordered. | **Critical defer.** Phase-051 scripted handshake/interleaving/cancellation/reconnect and App-generation evidence remains prerequisite; only then assess event-family modules under unchanged App lifecycle. |
| Startup worker acceptance/retry | `startup.rs` producer; `drain_startup_events` in `app.rs` | One worker result family carries membership/rank/breadth/industry/ETF/completion; startup generation, retry deadline, first-frame/startup sequencing, and App commits are shared. | **Keep centralized / high risk.** No startup result dispatcher or generic outcome envelope. |
| Rank, breadth, industry, and RS refresh scheduling and accepted presentation workflows | feature modules through App scheduling in `run` | Feature-specific in-flight/deadline/stale/selection/cache/plan identities and current render values share App scheduling order. | **Keep feature-local with App scheduling.** Requires a dedicated feature-owner/invalidation proof; do not create a generic refresh engine. |
| Rendering coordination and viewport observation | `render.rs` + panel renderers; App composition loop | App selects frame timing/order; renderers read `&App`. Detail/group viewport methods perform bounded `Cell` UI observation used by App scroll reconciliation. | **Keep current owners.** Any render change needs terminal-size and frame evidence; no renderer state or mutable App boundary. |
| Generic getter maintenance | private `app_accessors.rs` | Existing public inherent paths, return borrows, renderer/test consumers, and Phase-052 compatibility policy. | **Safe maintenance only.** Frozen set; new admission requires Phase-064 purity evidence. No visibility cleanup on repository non-use. |
| Public direct fields and infrastructure/time-sensitive reads | `App` current public fields and `app.rs` methods | Public path compatibility; socket/client delegation, preference projection, and diagnostic-time semantics are not generic presentation reads. | **Requires dedicated evidence / retain.** Do not add competing getter paths or narrow visibility under this program. |

## Ownership and acceptance boundary ledger

The following cross-boundary facts explain why apparent App size is not an
extraction target by itself.

| Boundary | Immutable producer or helper owns | App retains | Prohibited simplification |
|---|---|---|---|
| Startup | background IPC work and `StartupEvent` construction | startup generation, retry, and all current UI commits | generic startup event dispatcher. |
| Live | persistent transport/session delivery | session generation, diagnostic/integrity observations, recovery/UI application | one-shot connection reuse, general event bus, or transport-owned App state. |
| Membership/group | one-shot transport mechanics and immutable response projection | pending request/group/generation/TTL acceptance, model and live replacement | shared group/membership lifecycle manager. |
| Mutation/reorder | command execution and typed outcome | optimistic presentation, current fence/context acceptance, status and reconciliation | universal command completion handler. |
| Stock Detail | snapshot worker result | page/origin/security/connection-generation acceptance and restoration | generic page transition engine. |
| Renderer | widget construction and bounded viewport measurement | frame timing, UI state, scroll reconciliation, all mutations | mutable renderer or renderer-owned state. |

Distinct generation values remain intentionally non-unifiable: startup, live
session, membership, group activation, Stock Detail, and RS/benchmark plans
fence different lifetimes. A central counter, generic envelope, or common
workflow engine would weaken their named acceptance contracts.

## Evidence gates for future work

No listed gate authorizes an extraction automatically. A proposed change must
first identify one existing owner and show it does not leak App writer,
lifecycle, request/fence, selection, or render coordination authority.

| Area | Minimum additional evidence |
|---|---|
| Event loop | Scripted first-frame/startup/pre-render-drain/draw/poll/no-key/key/quit/post-poll-live/due-refresh trace; before/after render count and poll interval; stale/generation cases affected by order; five-run frame/event workload. |
| Action/non-modal routing | Satisfy Phase-068's complete Action mapping/precedence, navigation, Stock Detail, group/membership, mutation/reorder/rank-add, owner-proof, equivalence, and local-rollback gate; preserve detail-scroll fallthrough. |
| Stock Detail | Successful result, wrong security, repeated open/close, and Watchlist/Rank/ETF identity-and-index fallback cases under current connection generation. |
| Group/membership | Current success/error/timeout/dispatch failure/stale success/exact request identity/live replacement sequencing, plus selection and pending/retry effects. |
| Live | Scripted handshake, ensure ordering, event/response interleaving, malformed/error paths, cancellation, reconnect delay, obsolete wrapper generation, App recovery/integrity/diagnostic effects. |
| Rendering | Terminal-size/widget-output and group/detail viewport fixtures; five-run frame evidence for changed render path. |
| Public/infrastructure accessor work | Phase-052 consumer/compatibility evidence across binary/example/test/docs and dedicated client/persistence/observability semantics review. |

## Roadmap disposition

The App roadmap is now deliberately narrow:

1. **Completed safe improvement:** retain and govern the private frozen
   `app_accessors.rs` implementation split. It is maintenance-only, not a
   platform for broad accessor cleanup.
2. **Deferred high-risk work:** `app_event_loop.rs`, live application/session
   work, high-risk navigation/group/membership/Stock Detail transitions, and
   any generic abstraction remain blocked by the evidence gates above.
3. **Existing feature-local ownership:** rank/breadth/industry/RS, picker,
   rows/detail, status, membership, reorder, and live feature modules remain
   the correct local policy homes while App retains main-thread commits and
   scheduling.
4. **No justified next extraction:** current evidence identifies no standalone
   responsibility whose movement would reduce coupling without introducing a
   second App state/lifecycle owner.

## Verification and rollback

This inventory is documentation/governance only. Future implementation must
run the area-specific evidence above plus architecture, state ownership, live,
transition, renderer/performance, public API, full regression, formatting, and
clippy checks.

Rollback of Phase-067 is local: remove this inventory, linked roadmap/ownership
notes, report, and governance assertion. No runtime, IPC, daemon, wire,
persistence, configuration, or binary rollback is required.
