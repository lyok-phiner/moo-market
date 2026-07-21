# TUI Module Ownership and State Architecture Audit

## Scope and decision

Phase-053 is an audit and design record. It makes no feature, UI, IPC,
daemon, OpenD, persistence, renderer, or state-transition change. It does not
authorize a mechanical module split.

The TUI has a sound authority direction:

```text
OpenD -> Daemon -> IPC v1 DTO -> App-owned presentation/UI state -> Renderer
```

`App` is the main-thread presentation-state coordinator. Background workers
perform bounded IPC work and publish immutable outcomes over channels; they do
not own or directly mutate `App` state. The daemon remains authoritative for
market, watchlist, subscription, connection, cache, ranking, and remote
mutation state.

This document supplements the permanent state inventory in
`docs/state_ownership_governance.md`, the one-shot IPC audit in
`docs/tui_ipc_access_boundary.md`, and the persistent-session audit in
`docs/tui_live_ipc_session_boundary.md`.

## Responsibility and ownership map

| Responsibility | Current owner | Risk | Recommendation |
|---|---|---|---|
| Composition root, event loop, global presentation/UI state | `app.rs::App` | High: central lifecycle and many feature fields | Keep `App` as the sole main-thread state root. Consider only an event-loop/accessor extraction after live lifecycle evidence is frozen. |
| Input normalization and action routing | `input.rs`; `app_actions.rs` | Medium: one exhaustive action match touches several feature families | Retain the exhaustive dispatcher and feature semantics. Later route cohesive existing families through named private handlers; do not centralize state elsewhere. |
| Startup/reload and first-frame scheduling | `app.rs`, `app_init.rs`, `startup.rs`, `app_reload.rs` | High: startup generation, retry/backoff, membership-to-live ordering | Keep generation and accepted-result application in `App`; workers publish outcomes only. |
| Watchlist selection, focus, group picker, modal, page, and scroll state | `App` plus `model_types.rs`, `app_group_picker.rs`, `app_detail_scroll.rs` | Medium: state is shared by input and render paths | Keep it TUI-owned. Keep reusable selection primitives shared; move only page-local state families after consumer/re-export inventory. |
| Watchlist membership refresh and group activation | `membership_refresh.rs`, `group_activation.rs`; App acceptance in `app_membership.rs` / `app_group_picker.rs` | High: request IDs, timeout text, group identity, stale generations | Preserve worker-local request construction/validation and App-owned freshness acceptance. No transport-policy migration. |
| Watchlist mutation and reorder | `watchlist_mutation.rs`, `reorder_worker.rs`, `app_reorder.rs`, `app_status.rs` | High: daemon fences, order rollback, typed transport failure mapping | Retain worker command/outcome ownership and App reconciliation. Daemon remains mutation authority. |
| Persistent live IPC session | `ipc_live.rs`; App lifecycle/application in `app_live.rs` | High: handshake, ensures, event/response interleaving, reconnect, cancellation, diagnostics | Keep as a cohesive persistent-session adapter. Do not reuse one-shot `TuiIpcConnection` here. |
| One-shot IPC mechanism | private `ipc_connection.rs`; feature facades and `TuiIpcClient` | Medium/high: timeout, response and request-correlation compatibility | Keep transport mechanics private and narrow. Features retain IDs, timeouts, response validation, and App state policy. |
| Presentation model construction and formatting | `model_build.rs`, `model_format.rs`, `model_types.rs` | Medium: shared types include page, selection, dashboard view, and picker types | Retain DTO-to-presentation conversion below App and above renderers. Plan page-family type extraction only with re-export/renderer inventory. |
| Feature presentation workflows | `market_breadth.rs`, `period_rank.rs`, `us_industry_monitor.rs`, relative-strength modules, `etf_market.rs` | Medium: refresh/stale/cache semantics are feature-specific | Keep each workflow/cache feature-local and App-written; do not merge into a generic state manager. |
| Status, freshness, integrity, and flash presentation | `status_arbitration.rs`, `live_diagnostics.rs`, `data_integrity.rs`, `price_flash.rs` | Medium: display correctness depends on bounded lifecycle semantics | Retain separate presentation subsystems with their documented invalidation/expiry policies. |
| Top-level layout and panel rendering | `render.rs`, private `render_*` panels, `render_helpers.rs`, components/theme | Medium: broad terminal-size/layout regression surface | Retain renderer ownership and panel composition. Extract only a cohesive layout or watchlist panel boundary with fixture and frame-performance evidence. |

## Mutable-state ownership review

### State that belongs in `App`

`App` correctly owns state whose correctness requires coordination across input,
worker outcomes, live sessions, and rendering:

- `ScreenState`, current group, picker/modal/help/detail/page/focus/selection
  and scroll state;
- loaded presentation model, core-symbol presentation quotes, ETF display
  state, and display-only price flash state;
- worker handles/channels and pending request records;
- startup, membership, group activation, stock-detail, live-session, and
  relative-strength generation/fence values;
- status arbitration, live diagnostics, and data-integrity observations; and
- schedules/deadlines/in-flight markers for rank, breadth, industry, and
  relative-strength presentation refreshes.

These fields are not evidence that the TUI owns daemon authority. They are
presentation copies, UI state, local workflow lifecycle, or the acceptance
fences that prevent obsolete worker output from changing current UI state.

### State that should remain feature-local

The following state is already more cohesive below the App root and should not
be promoted to a generic App-wide abstraction:

| Feature-local owner | Local state/policy | App boundary |
|---|---|---|
| `watchlist_mutation.rs` | monotonic mutation IDs, typed transport classification, command/outcome shapes, response fence validation | App dispatches a command and accepts/reconciles the outcome. |
| `reorder_worker.rs` + `app_reorder.rs` | serialized request execution; pending base/target orders and rollback/confirm policy | App owns current order and stale/fence acceptance. |
| `membership_refresh.rs` | ordered configured-group then configured-members exchange, shared request ID, timeout text, response validation | App owns membership generation, TTL, reload/live effects, and display state. |
| `group_activation.rs` | generation-correlated query and response projection | App owns coalescing, current-group selection, and stale completion rejection. |
| `startup.rs` | worker event composition and background IPC execution | App owns startup generation, retry/backoff, and state commits. |
| `ipc_live.rs` | owned client thread/session lifetime, handshake, ensure ordering, reconnect loop, event forwarding, drop/join cleanup | App owns session generation, restart decision, diagnostics and UI application. |
| presentation workflows | rank/breadth/industry/RS stale, retry, prior-result, or cache semantics | App schedules and applies accepted results on its main thread. |

### State that should remain shared presentation types

`WatchlistContext`, selection/focus enums, `DetailScroll`, `LoadedViewModel`,
rows/details, group-picker values, and status/view enums are legitimate shared
presentation contracts between App feature methods and renderers. They must not
move into daemon/IPC/domain ownership merely because multiple TUI modules read
them. A later page-family extraction must preserve existing `tui::model`
re-exports until a public/consumer review proves a narrower surface safe.

### Generation and stale-result invariants

The audit found distinct generations because they fence distinct lifetimes;
they must not be consolidated merely for cosmetic field-count reduction.

| Fence/lifetime | Writer | Acceptance rule |
|---|---|---|
| Startup | App | Ignore worker from a non-current startup generation. |
| Group activation | App/feature request construction | Match active generation and requested group before applying. |
| Membership | App | Match pending request, group, membership/connection generation, TTL and mutation context. |
| Watchlist mutation/reorder | Feature command plus App | Match request/fence and reconcile only the current expected membership/order. |
| Stock detail | App | Match selected canonical security, detail request generation, and daemon connection generation. |
| Live session | App | Drop `TuiLiveUpdates` from an obsolete session generation. |
| Relative strength/benchmark | App feature | Use plan/validation/cache identities and request generation before publishing derived data. |

No evidence supports moving these checks into renderers, generic transport, IPC
DTOs, or daemon policy.

## Oversized-module analysis

Measured production line counts at audit time use physical lines and exclude
`*_tests.rs`. Existing caps and the executable oversized inventory remain in
`docs/architecture_modularity_registry.toml`.

| Module | Measured lines | Responsibility groups and coupling | Candidate / risk |
|---|---:|---|---|
| `app.rs` | 821 | App fields, main event loop, startup drain, shared accessors, RS planning, group refresh | High. App is intentionally the state root. Only separate event-loop orchestration and read-only accessors after app/live lifecycle evidence; do not move state. |
| `app_live.rs` | 587 | live restart, channel drain, event application, quote/detail projection, RS history/cache handling, diagnostics/recovery | High. Event families share session generations and update ordering. Candidate only after scripted event/reconnect/cancellation evidence. |
| `render.rs` | 557 | top-level chrome, page selection, responsive layout, dashboard/watchlist composition, group tabs | Medium. Layout and width policy are cohesive. A named layout/watchlist composition extraction is plausible only with terminal-size fixtures and five-run frame evidence. |
| `app_actions.rs` | 470 | exhaustive action dispatch, selection navigation, focus routing, watchlist commands, rank actions | Medium. Candidate is routing existing action families to their current feature modules; preserve exact keys, focus and status behavior. |
| `ipc.rs` | 453 | synchronous feature-operation facade, request builders, response mapping, compatibility/probe paths, live launcher | High. Phase-049/050 moved only selected one-shot mechanics. Preserve facade behavior; future work is separate and must not conflate live IPC. |
| `ipc_live.rs` | 447 | persistent stream connect/handshake, ordered ensures, event/response loop, reconnect and drop/join lifecycle | High. Cohesive adapter; extraction remains deferred by Phase-051. |
| `model_types.rs` | 423 | selection/focus/navigation primitives, dashboard rows/details, group picker, status and view state | Medium. Page-family model modules are a candidate, but common UI primitives must stay shared and re-exports/type paths require compatibility evidence. |
| `market_breadth.rs` | 396 | snapshot presentation, stale/error workflow, display derivation | Low/medium. Currently cohesive enough; no split justified by line count. |
| `live_diagnostics.rs` | 388 | bounded event observations, health/stall/recovery diagnostics | Medium. Keep together because health derivation and observation lifecycle share invariants. |
| `watchlist_mutation.rs` | 367 | IDs, typed error classification, exact response validation, serialized worker | High behavior risk despite size. Cohesive mutation adapter; no split justified. |

The relative-strength benchmark extraction is a completed precedent, not a
reason to split unrelated TUI modules. `render_*` and `app_*` sibling modules
already show that the codebase uses owner-local, responsibility-based
extractions rather than line-range movement.

## Rendering boundary audit

Render modules consume `&App`, immutable presentation values, theme, and
Ratatui widget/layout types. The audited render paths do not construct IPC
requests, own daemon/OpenD clients, perform filesystem/network I/O, accept
`&mut App`, or declare renderer-owned business/cache/workflow state. Existing
architecture tests enforce these boundaries.

`model_build.rs` is the appropriate DTO-to-presentation construction boundary;
`model_format.rs` and renderer helpers perform display formatting only. TUI
workflows may derive display-only rank movement, breadth percentages,
relative-strength windows, price flash, and status text, but must not duplicate
daemon quote/rank/business authority.

One deliberately narrow presentation coupling exists: `render_visible_group_tabs`
records viewport width through an interior-mutable `Cell` via
`App::set_visible_group_viewport_width(&self)`. It is UI layout observation,
not IPC/business mutation, and the value feeds group-tab scroll reconciliation.
It nevertheless means that the top-level renderer is not perfectly referentially
transparent. Do not silently generalize this pattern. If render composition is
later changed, make viewport measurement an explicit render-layout input/output
while preserving current tab selection, scroll offset, and terminal-size
behavior.

## Safe future refactoring sequence

No extraction is authorized by this audit. The following is the earliest safe
order, subject to the roadmap entry gates and remeasurement:

1. **Completed — model page families (`model_types.rs`, medium):** Phase-054
   moved dashboard/watchlist values to `model_watchlist.rs` and the group-picker
   family to `model_picker.rs`, retaining all `tui::model` re-exports. Shared
   selection/focus/page/scroll primitives remain in `model_types.rs`; no
   further model move is implied without new consumer evidence.
2. **Completed — renderer layout composition (`render.rs`, medium):**
   Phase-055 moved deterministic responsive rectangle policy and terminal-size
   tests to private `render_layout.rs`. Widget composition, App/model reads,
   styles, render ordering, and group-tab viewport observation remain in
   `render.rs`. A later watchlist-panel extraction requires separate fixture
   and frame-performance evidence.
3. **Action-family routing (`app_actions.rs`, medium):** Phase-056 recorded
   the key-to-action-to-feature ownership matrix and Phase-057 completed the
   narrow modal helper. Phase-058 records navigation/focus/page ownership:
   retain central stock-detail/detail-scroll/modal precedence and cross-panel
   routing; detail, picker, visible groups, manual input, selection, rank, ETF
   and stock-detail modules retain their local invariant logic. Phase-059
   confirms no high-risk source extraction is safe yet: Stock Detail, group
   activation, membership/live replacement, reorder and cross-panel routing
   require evidence-first fixtures before any implementation. Phase-060
   specifies those Stock Detail, group-activation, and cross-panel fixture
   matrices. Phase-061 makes the Stock Detail and group-activation baseline
   cases executable with private test-only channel helpers, without a
   production test seam. Phase-062 reassesses the fixtures and confirms that
   no independent high-risk navigation extraction boundary is proven. A generic
   navigation router remains deferred.
4. **Live application (`app_live.rs`, high):** first execute Phase-051's
   evidence freeze for handshake, initial-ensure order, interleaving,
   reconnect, cancellation, diagnostics, App generation and stale events.
   Only then consider private event-family application modules.
5. **App root (`app.rs`, high):** Phase-063 inventories App fields, event-loop
   order, worker acceptance, and commit paths. Retain the App state root and
   `run` composition loop: collection, acceptance, draw, poll, and post-poll
   refresh ordering are one lifecycle contract. Phase-064 narrows the only
   completed the private implementation-only getter grouping with exact App
   paths and signatures retained; Phase-066 validated its consumer boundary.
   Phase-067 finds no further justified App extraction. Setters, `Cell` layout
   observation, infrastructure or time-sensitive diagnostics reads, and
   feature-local derived getters remain at current owners; event-loop
   extraction, generic event framework, live drain, and navigation/outcome
   commits remain deferred pending their independent evidence gates.

`ipc_live.rs` remains a separately deferred high-risk candidate. Neither it
nor a persistent session may be folded into `TuiIpcConnection::exchange`.

## Migration and rollback contract

Every future extraction must be one owner-local, behavior-preserving change:

- capture before/after line counts and dependency/ownership metrics;
- freeze affected keys, request IDs, response/error text, event ordering,
  timeout/reconnect behavior, generation/fence acceptance, rendering fixtures,
  public re-exports, and state writer/lifetime/invalidation facts as applicable;
- move tests with the responsibility they verify; do not delete tests to reduce
  file size;
- retain `App` as main-thread writer and daemon as upstream authority;
- run focused ownership/lifecycle/render tests plus architecture/state/IPC
  governance, full regression, clippy, and a five-run performance run when a
  render or hot event path changes;
- revert the single extraction commit by restoring the private implementation
  to its source owner. Do not require a daemon, IPC v1, persistence, or
  matching-binary rollback for an owner-local TUI module extraction.

A proposal that changes behavior, folds unrelated feature families together,
adds a dumping module (`common`, `shared`, `utils`, or `misc`), weakens a guard,
or lacks stale-result and rollback evidence must be rejected or deferred.
