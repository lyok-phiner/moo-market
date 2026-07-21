# TUI App State and Event-Loop Ownership Audit

## Scope and decision

Phase-063 audits `App` as the central TUI state container and event-loop
coordinator. It changes no runtime behavior, scheduling, render cadence, input
mapping, action routing, IPC, daemon/OpenD behavior, worker lifecycle,
generation rule, App field owner, or UI output.

**Decision: retain `App` as the sole main-thread presentation/UI writer and
retain `App::run` as the composition-loop owner.** The event loop is short but
behaviorally dense: collection order, worker draining, rendering, poll timing,
input routing, and post-input refresh work form one visible lifecycle contract.
No event-loop extraction is authorized. A later read-only accessor grouping is
potentially lower risk only after the explicit evidence gates below; it must not
move fields, commits, interior layout observation, or lifecycle decisions.

The permanent update direction remains:

```text
OpenD -> Daemon authority -> immutable IPC DTO/outcome -> App main thread -> Renderer (&App)
```

## App responsibility inventory

| Responsibility | Current owner | State dependency | Risk / decision |
|---|---|---|---|
| Root presentation/UI state storage | `App` fields in `app.rs` | every feature's current UI, presentation copy, pending record, worker endpoint, and generation | Critical. Keep centralized; a field partition must not imply multiple writers. |
| Terminal first frame and startup scheduling | `App::run`, `load_initial`, `StartupWorker` | process start time, first-frame metric, startup generation/retry/worker, initial group | High. First draw before startup work and timing events are observable operational behavior; retain. |
| Pre-render maintenance drain | `App::run` | status expiry, startup/membership/group/live outcomes, RS retry, group refresh | High. Existing order determines which accepted values appear in the next frame. Retain exact ordering. |
| Rendering schedule | `App::run` plus `render::draw` | current immutable/renderable App snapshot, frame timing | High. App selects when rendering occurs; renderer remains read-only except documented viewport observation. No event framework. |
| Input collection and action routing | `App::run`, `input::map_key_event`, `App::apply` | modal visibility, page/focus state, action precedence | High. Keep key translation in input and final action/page state commit in App. |
| Post-input maintenance and periodic feature refresh | `App::run` | live queue, rank/breadth/industry deadlines and in-flight flags | High. Current second live drain and post-poll refresh order are lifecycle semantics. Retain. |
| Startup result acceptance | `drain_startup_events` | startup generation/worker, retry attempt/deadline, membership/rank/breadth/industry/ETF presentation workflows | High. One worker emits several feature result families; App determines generation validity and commits. |
| Live session result acceptance | `app_live.rs` methods on `App` | session generation, model, diagnostics, integrity, flash, RS cache, membership | Critical. Phase-051 retains the persistent adapter and App application policy. No move. |
| One-shot feature worker outcome acceptance | App membership/group/mutation/reorder/stock-detail methods | pending records, request/group/security identity, membership/connection/detail generations, optimistic state | Critical. Keep feature acceptance/coherence at existing owners under the same App writer. |
| Navigation and modal commit | `App::apply` plus feature modules | page/focus/selection/modal/scroll/origin/pending state | High. Phase-058–062 evidence retains central precedence and feature-local invariants. |
| Read-only renderer/probe accessors | `app.rs` and owner-local App impl modules | immutable presentation/UI views | Medium. Candidate only for mechanically private accessor grouping after visibility/consumer/render/probe evidence; no field move. |

## Event-loop boundary audit

### Current cycle

`App::run` intentionally follows this sequence:

```text
first frame draw + metric/timing
-> load_initial
-> loop:
     status synchronization/expiry
     startup, membership, group activation, live outcome drains
     RS retry and group-refresh attempt
     draw + frame metric
     bounded terminal poll and optional mapped Action / App::apply
     second live drain
     due rank, breadth, industry refresh attempts
```

The loop coordinates, but does not own, all feature policies. Feature modules
own their result shapes and state-specific logic; the App main thread owns
whether/when their effects become the current presentation state.

### Why collection, commit, and scheduling must remain together

- A startup worker can emit membership, rank, breadth, industry, ETF and
  completion events. The startup generation gate and retry deadline sit with
  the App fields that decide which outcome is current.
- Live drains also drain membership, reorder, mutation and stock-detail
  channels before applying queued live events. This ordering interacts with
  current model membership and feature outcome acceptance.
- The first frame precedes `load_initial`; changing that order changes startup
  timing and visible first-frame behavior.
- The loop draws after pre-render outcome drains but before input poll; it then
  performs a second live drain and due refresh attempts. Moving only a
  “collection” phase would still need exact commit/render/poll boundaries and
  would create a disguised event framework.
- `main_poll_timeout_at` currently returns the established 100ms live-update
  poll interval. A scheduler helper must not silently alter terminal input
  responsiveness, live drain cadence, or refresh timing.

Therefore splitting `run` into an event collector that returns generic events,
or placing an App mutation dispatcher behind a generic event bus, is rejected.
It would either change order or construct a second owner of state transitions.

## State-field classification

The table classifies field families by current semantic owner, not by Rust
visibility. Every App field remains main-thread written unless the named
feature's worker owns only a channel endpoint or immutable outcome.

| Field family | Class | Current semantic owner | Writer / invalidation | Extraction decision |
|---|---|---|---|---|
| `state`, `current_group`, picker, help/detail/modal, page/focus, watchlist/group cursor/scroll, detail viewport/scroll | UI state + current presentation root | App/navigation/picker/detail owners | App action/result commits; model/page/modal/viewport reconciliation | Keep in App. They cross action, render, reload, and restoration boundaries. |
| `core_symbols`, `core_quotes`, `etf_market`, loaded rows/details, `price_flash` | Presentation caches/projections | App/live/reload feature owners | accepted daemon views/events; membership/current universe replacement; timed expiry | Keep App-owned presentation copies; no daemon authority. |
| `period_rank*`, `market_breadth`, `us_industry_monitor`, `selected_industry_code` | Feature presentation workflow + selection/deadline state | respective feature modules through App | accepted query result/error/deadline; selection reconciliation | Feature logic is already local. Keep stored workflow fields in App because loop scheduling and render share them. |
| `relative_strength`, benchmark config/validation/cache/plan/generation fields | Derived presentation feature/cache | RS feature under App | validation/plan/session identities, accepted history/events, retries | Keep; Phase-023 already extracted cohesive internals. No App-field move. |
| `live_updates`, session generation, diagnostics, integrity | Persistent session coordination + diagnostics | App plus `ipc_live.rs` adapter | App restart/replacement; wrapper generation; accepted event observations | Critical defer under Phase-051. |
| startup generation/worker/retry fields | Async coordination/lifecycle | startup feature under App | App schedules/retries and accepts current worker generation | Keep. One lifecycle domain. |
| membership state/pending/worker/generation/TTL and group activation pending/inflight/generation/worker | Async coordination + navigation lifecycle | membership/group feature under App | App fences request/group/generation and commits model/live effects | Keep. Phase-059–062 reject movement pending more fixtures. |
| mutation/reorder pending, channels, allocator | Async remote-mutation coordination | mutation/reorder feature under App | feature command/worker; App fence/outcome/optimistic reconciliation | Keep. Remote authority remains daemon-side. |
| stock detail page/generation/channels | Page lifecycle coordination | stock-detail feature under App | App page predicate, generation/security/connection acceptance, origin restoration | Keep. Phase-061 fixtures protect this boundary. |
| `client`, daemon status, status arbitrator, benchmark diagnostics, process/first-frame timing | Infrastructure/presentation coordination | App composition root | construction, current daemon status, App status commits, process lifetime | Keep. They are shared composition inputs, not feature business authority. |

## Worker acceptance and generation ledger

| Outcome source | Immutable producer owns | App accepts only when | App commit / discard consequence |
|---|---|---|---|
| Startup worker | background IPC composition and `StartupEvent` | worker generation equals `startup_generation` | applies feature result, retry state, or worker completion; obsolete worker ignored. |
| Live wrapper/session | persistent stream/worker delivery | wrapper generation equals `live_session_generation` | applies diagnostics/integrity/model/RS changes; obsolete wrapper not drained. |
| Membership worker | configured-group/member exchange outcome | pending request ID, epoch/version/generation semantics are current | replaces membership/model and may rebuild/restart live; stale/lower result ignored. |
| Group activation worker | one-shot selected-group query outcome | response generation and group equal current pending activation | applies selected-group model/live replacement or error; stale response discarded. |
| Mutation worker | typed mutation outcome | pending request/fence/membership context is current | confirms/reconciles/publishes status; daemon remains authority. |
| Reorder worker | serialized remote reorder outcome | pending ID and membership/connection fence are current | retains optimistic order, reconciles remote/base order, or ignores stale completion. |
| Stock-detail worker | snapshot result/error | Stock Detail page plus request generation, canonical security, compatible connection generation | updates detail state or ignores late/obsolete outcome. |
| Rank/breadth/industry synchronous feature calls | operation response/error | feature in-flight/deadline/current presentation context | feature workflow records success/error/stale presentation; App schedules next deadline. |

Generation fields are deliberately not unified: each fences a distinct lifetime.
A central counter or generic outcome envelope would erase request/session/page
semantics and is not an approved simplification.

## Future refactoring decisions

| Candidate | Decision | Required proof before implementation |
|---|---|---|
| `app_event_loop.rs` extraction | **High risk / defer** | Scripted before/after evidence for first frame, every pre-render drain order, render count/order, poll timeout, key/action order, post-poll second live drain, due refresh order, quit/error behavior, and performance. Must retain App as caller and writer. |
| Generic event queue/bus or event framework | **Rejected** | Would create a second transition model/owner and can reorder outcomes. Explicitly out of scope. |
| Extract event collection without commits | **Rejected now** | Collection is coupled to which channels are drained and to current generation/pending acceptance. A helper that returns generic events adds indirection without a proven owner. |
| Read-only App accessor grouping | **Completed; maintenance only** | Phases 065–066 privately moved and validated the frozen generic observational getter set with unchanged App paths/signatures. Phase-067 authorizes no further cleanup: exclude setters, `Cell` writes, client/delegating infrastructure reads, diagnostics/time reads, scheduling, lifecycle, public fields, and feature-local derived getters. See `tui_app_accessor_consumer_validation.md` and `tui_remaining_app_boundary_risk_inventory.md`. |
| Extract first-frame instrumentation | **Needs fixtures** | Freeze metric/timing/log fields and order relative to first draw and `load_initial`; show no terminal or App state ownership changes. |
| Move feature workflow fields out of App | **Keep centralized** | Workflows may keep methods/types feature-local, but loop/render/action coordination requires one current App-owned presentation snapshot. Any field move needs a dedicated state-owner and invalidation plan. |
| Live drain / session orchestration | **Critical defer** | Blocked by Phase-051 handshake/interleaving/cancellation/reconnect evidence and live session ownership. |
| Navigation/stock/group outcome commit | **Critical defer** | Blocked by Phase-058–062 matrix/fixture gaps; no independent owner proven. |

## Verification and rollback

Before any App/event-loop implementation work, freeze and execute an explicit
loop trace covering: first-frame draw/timing, startup scheduling, each drain
family in order, render, poll timeout/no-key/key/quit paths, second live drain,
and due rank/breadth/industry refresh sequence. Add feature-specific generation
and stale outcome cases where a changed call order can affect acceptance.

Required validation includes focused loop trace tests, startup/live lifecycle,
transition fixtures, renderer/performance governance, state ownership and TUI
architecture boundaries, full regression, clippy, and a five-run frame/event
workload if scheduling or hot-path work changes.

This audit is documentation/governance only. Rollback is local: remove this
record, report, roadmap prerequisite note, and governance assertion. No runtime,
IPC, daemon, wire, persistence, configuration, or binary rollback is required.
