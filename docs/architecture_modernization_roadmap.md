# Architecture Modernization Roadmap

## Purpose

This roadmap turns the controlled technical debt identified in Phases 020–021 into an ordered, reversible modernization program. It is a planning contract, not authorization for broad refactoring.

The executable roadmap is `docs/architecture_modernization_registry.toml`. Current module caps and measured debt remain in `docs/architecture_modularity_registry.toml`; dependency rules remain in `docs/architecture_dependency_registry.toml`.

## Roadmap principles

- Modernize by semantic responsibility, never by arbitrary line ranges.
- Preserve the registered domain, daemon, IPC, TUI, infrastructure, and renderer owners.
- Complete one bounded extraction and its rollback evidence before starting the next high-risk candidate.
- Prefer private sibling modules under the same owner and layer.
- Do not create `common`, `shared`, `utils`, or `misc` modules.
- Do not combine architecture extraction with feature, wire, persistence, configuration, or policy changes.
- A roadmap entry is eligible only after its prerequisites and evidence gates are satisfied.
- Deferral is safer than an unverified type move, state move, or cross-layer abstraction.

## Migration waves

### Wave 0 — Continuous guardrails

Keep all current oversized-module caps, dependency edges, exceptions, SCC membership, external crate placement, and owner registries executable. Every future architecture phase captures the same graph metrics before and after.

### Wave 1 — TUI relative-strength benchmark cohesion

First candidate: `src/tui/relative_strength/benchmark.rs`.

Proposed private sibling boundaries under the unchanged relative-strength owner:

1. benchmark configuration and validation;
2. request planning and plan identity;
3. benchmark series cache and retry state.

Migration must preserve all public re-exports, full-`Security` identity, cache generation semantics, request payload hashes, validation behavior, and benchmark performance. Inline tests move with the responsibility they verify; no test is deleted merely to shrink the production file.

### Wave 2 — IPC request dispatch cohesion

Second candidate: `src/ipc/handlers.rs`.

Move remaining inline request families into named `handlers_*` adapter modules while retaining one exhaustive request dispatcher. This wave must not change `IpcRequest`, `IpcResponse`, `IpcEvent`, request IDs, error mapping, event ordering, codec framing, or daemon service ownership.

### Wave 3 — Daemon watchlist service cohesion

Third candidate: `src/daemon/service_watchlist.rs`.

Separate custom-group cache/query coordination from mutation orchestration and watchlist view reads. All methods remain implementations of daemon-owned service authority. Cache invalidation, upstream mutation ordering, persistence, rate-limit behavior, and subscription ownership must remain unchanged.

### Wave 4 — Lower-risk owner-local extractions

Proceed only after Waves 1–3 produce stable extraction patterns. Candidates include lifecycle config parsers, client protocol-family private adapters, market-breadth state/workflow separation, TUI model page families, renderer panel composition, and action-family routing.

Each remains within its existing layer and owner. Sequence is defined in the executable registry and may change only through measured roadmap review.

### Completed Wave 4 — TUI page-family presentation models

Phase-054 moved only two cohesive, TUI-owned dashboard page families from
`src/tui/model_types.rs` into private sibling modules:

1. `model_watchlist.rs`: dashboard rows, selected-detail display values,
   loaded dashboard model, status summary, and display state;
2. `model_picker.rs`: group-picker display values and pure group-view
   projection.

The stable `tui::model` facade continues to re-export every existing moved
path. App remains the main-thread state writer, renderers remain readers,
and the moved types remain presentation-only: they are not domain or IPC DTOs.
The remaining selection, focus, scroll, and page primitives stay in
`model_types.rs` because they are shared UI contracts, not a page-local family.
Rollback restores the two private module contents to `model_types.rs` while
preserving facade re-exports.

### Completed Wave 4 — TUI modal routing helper

Phase-057 moved only modal `Action` classification and the corresponding
App-owned modal transition dispatch into private `app_modal_routing.rs`.
`input.rs` still owns physical-key/modal precedence, and `App::apply` still
owns stock-detail/detail-scroll precedence plus the exhaustive non-modal
dispatch. The helper owns neither physical keys nor state authority: its pure
classifier maps an existing `Action`, and its App method commits the established
picker/help/manual feature calls. No worker, IPC, generation, stale-result,
focus-restoration, or navigation policy moved. Rollback restores the modal arms
to `app_actions.rs`.

### Phase-062 — post-fixture navigation reassessment

Phase-061's executable fixtures improved high-risk navigation evidence but did
not prove a new owner-local extraction boundary. Phase-062 therefore retains
Stock Detail transitions, group activation App acceptance, selection
reconciliation, and cross-panel routing at their current owners. It corrects
the transition matrix to record actual detail-scroll fallthrough behavior and
strengthens the remaining `app_actions.rs` candidate prerequisites: complete
Stock Detail and group activation lifecycle cases, freeze the actual full
page/focus/modal/subfocus matrix, and prove a non-modal family has no
request/fence/lifecycle/selection authority leak. No navigation extraction is
authorized by the reassessment.

### Completed Wave 4 — TUI renderer layout composition

Phase-055 moved only deterministic responsive dashboard geometry from
`src/tui/render.rs` into private `src/tui/render_layout.rs`: breadth/rank/
watchlist and left-stack rectangle policy, its width constants, and the
terminal-size tests that prove it. Widget construction, panel ordering, theme
selection, App/model reads, and the existing group-tab viewport observation
remain in `render.rs`. The layout module owns no App state, IPC, I/O, daemon,
or lifecycle behavior. Rollback restores the private layout policy and tests to
`render.rs`.

### Phase-063 — App state and event-loop reassessment

Phase-063 maps App field families, the `run` loop trace, worker acceptance, and
UI commit paths. It retains App as the single main-thread presentation/UI
writer and retains `run` as the composition-loop owner: first frame, startup,
pre-render drains, draw, poll/action, second live drain, and due refresh order
are one lifecycle contract. No event-loop extraction or generic event framework
is authorized. Phases 064–065 established and implemented a private,
implementation-only grouping for a frozen narrow subset of existing pure
generic presentation getters, preserving exact App paths/signatures. Phase-066
validated all consumer paths and authorizes no further cleanup: setters,
interior layout writes, client/delegating infrastructure reads, time-sensitive
diagnostics, scheduling, lifecycle policy, public fields, feature-local derived
getters, and unused-looking public APIs remain at current owners. The `app.rs`
candidate now requires an exact loop trace, acceptance fixtures, and dedicated
ownership evidence before any work beyond accessor maintenance. Phase-067's
final risk inventory confirms no further standalone App extraction target:
keep event-loop, worker acceptance, lifecycle, refresh scheduling, rendering
coordination, and high-risk navigation at their current owners until their
separate evidence gates are met. Phase-068 completes the remaining non-modal
Action-family matrix and requires executable precedence, navigation, Stock
Detail, group/membership, mutation/reorder/rank-add, owner-proof, equivalence,
and rollback evidence before any action-routing movement; it authorizes no
extraction or framework. Phase-069 freezes those requirements as the
long-term action-routing maintenance and regression baseline, including
precedence/no-action/quit-back/detail-scroll behavior and ownership-drift
rejection.

### Phase-070 — TUI UI optimization roadmap and visual audit

Phase-070 opens a separate presentation-only optimization program after the
App/action ownership cycle. It authorizes no UI implementation yet. The first
P0 work is deterministic visual baseline capture, responsive-threshold review,
help/action accuracy review, loading/error/stale state capture, and resolution
of the current `tui-theme.md` product-document versus `theme.rs` executable
Terminal Black palette conflict. Later UI work must preserve the one-palette
semantic theme API, `&App` renderer boundary, documented viewport observation,
App writer/action/lifecycle authority, daemon/IPC authority, and ETF scope.
No configurable themes, dashboard redesign, command palette, new data source,
or trading workflow is in scope. Phase-071 completes the first bounded
presentation change: the Watchlist table preserves its marker and data values
but orders columns as Last, Change%, Symbol, then responsive RS windows.
Phase-072 refines that same bounded hierarchy by compacting Last/Change% widths
and giving Symbol a larger flexible minimum, while retaining the existing RS
threshold formula and all state/data/action boundaries. Phase-073 further
improves Top30 scan density by replacing the standalone Move column with a
compact directional magnitude indicator in the Symbol cell; movement derivation,
ranking, selection, and data flow remain unchanged. No model, calculation,
navigation, or renderer ownership change occurred. See
`tui_ui_optimization_roadmap.md`.

### Wave 5 — High-risk lifecycle and public-surface work

TUI app/live/IPC lifecycle, daemon rate-limit/industry policy, watchlist reorder, public API model families, and IPC contract files require dedicated phases. These have broad lifecycle, state, public type, remote mutation, or compatibility risk and cannot be bundled.

### Wave 6 — SCC removal

Remove `daemon <-> ipc_contract` only through the coordinated migration described below. No earlier wave may opportunistically move status or event DTOs.

## Oversized-module strategy

All current oversized production modules are represented in the roadmap registry with:

- owner and current responsibility;
- semantic extraction candidate and intended target modules;
- risk and migration order;
- prerequisites and compatibility constraints;
- rollback boundary;
- required focused evidence and desired outcome.

A migration order is sequencing guidance, not a mandate to refactor a cohesive file. Before implementation, remeasure the file and graph. If a module became smaller or more cohesive through other work, the phase may close the candidate as no longer justified.

## SCC target architecture

Current graph:

```text
application daemon <-> IPC contract adapter
```

Target graph:

```text
foundation/domain contract views
        ↑                 ↑
application daemon       IPC contract adapter
        ↑                 ↑
        └──── IPC runtime bridge ────┘
```

The target places data-only status/event view DTOs below both daemon application policy and IPC message envelopes. The daemon owns internal state and constructs immutable contract views through explicit conversion. The IPC contract owns request/response/event envelopes but does not import daemon modules. IPC runtime adapters may depend on both.

Target dependency result:

- retain `daemon -> lower_contract_views`;
- retain `ipc_contract -> lower_contract_views`;
- retain `ipc_session -> daemon` and `ipc_session -> ipc_contract`;
- remove `ipc_contract -> daemon`;
- remove daemon dependence on IPC envelopes if event publication can be mapped in the runtime bridge; otherwise retain only an acyclic lower-view dependency;
- known SCC count becomes zero.

## DTO extraction strategy

1. Inventory every field and nested type reachable from v1 status responses and events.
2. Freeze representative v1 JSON fixtures, defaults, optional-field behavior, variant names, encoded sizes, and old-fixture decoding.
3. Introduce narrowly named data-only status/event view types in an approved lower domain/contract-view module; do not create a generic shared DTO package.
4. Add explicit, pure conversions from daemon snapshots to the view types.
5. Keep daemon internal authority types private to daemon where they express lifecycle or mutable state.
6. Update IPC envelopes to use the lower view types while preserving protocol-v1 serialization exactly.
7. Move event-envelope construction to the IPC runtime bridge if required to eliminate `daemon -> ipc_contract`.
8. Update re-exports and consumers in one coordinated daemon/TUI release.
9. Remove the registered exception and known SCC only after source and graph tests prove both directions are gone.

## SCC compatibility requirements

The migration is blocked unless all are true:

- IPC protocol version remains 1 unless an explicitly reviewed version change is chosen;
- existing v1 fixtures decode unchanged;
- newly encoded representative messages preserve variant names, field names, required/default behavior, and semantic values;
- representative encoded sizes remain within current budgets;
- daemon and TUI are built and released as a matching pair;
- no daemon mutable authority or retry/lifecycle policy enters DTOs;
- no IPC codec/session/runtime dependency enters the lower view module;
- public Rust re-export and type-identity impact is documented;
- domain and state ownership registries are updated before merge;
- full IPC, daemon, TUI, performance, release, and rollback evidence passes.

## SCC migration phases

1. **Evidence freeze:** add complete status/event compatibility fixtures and an ownership/type inventory; no type movement.
2. **Lower view introduction:** add data-only view types and conversions behind existing envelopes; no wire change.
3. **Envelope migration:** switch v1 envelopes to the extracted views with byte/JSON compatibility evidence.
4. **Event bridge migration:** move IPC envelope publication out of daemon authority if necessary.
5. **Graph closure:** remove daemon imports from IPC contract, update registries, prove zero SCCs, and package coordinated binaries.
6. **Observation and cleanup:** retain rollback artifacts for one release window, then remove temporary conversion compatibility code only after review.

Each phase is independently revertible. No phase may claim SCC removal before Graph Closure.

## SCC rollback path

- Before Graph Closure, revert the current phase and retain the prior envelopes/conversions.
- After a coordinated release, restore both previous daemon and TUI binaries together.
- Preserve protocol-v1 fixtures and the previous package checksums as rollback evidence.
- Do not run mixed pre/post-migration binaries.
- Do not delete old conversion code or release artifacts until the observation window closes.

## Refactoring safety model

Every future architecture task must provide a machine-readable or report table containing:

1. baseline and candidate commit identities;
2. before and after dependency edges;
3. before and after exceptions, SCCs, members, and external crates;
4. affected modules, layers, owners, visibility, and re-exports;
5. state ownership and writer/lifetime/invalidation impact;
6. IPC protocol, DTO, fixtures, sizes, ordering, and compatibility impact;
7. public API, config, persistence, operational, security, and observability impact;
8. release-profile performance workload and five-run evidence for affected hot paths;
9. old/new line counts and why every extraction boundary is cohesive;
10. focused, boundary, ownership, full locked, release, and checksum evidence;
11. explicit rollback command/scope and rollback compatibility;
12. deferred work and criteria for the next roadmap step.

A phase fails review if “no impact” is asserted without explaining why.

## Entry and exit gates

### Entry gate

- clean worktree and pinned baseline commit;
- candidate exists in the roadmap registry;
- prerequisites complete;
- current owner approves the responsibility boundary;
- no unrelated feature behavior in scope;
- compatibility fixtures exist before wire/public type work;
- before graph and line evidence captured.

### Exit gate

- behavior and ownership unchanged unless separately approved;
- after graph and line evidence captured;
- no new edge, exception, SCC member, crate placement, dumping module, or hidden re-export dependency;
- focused and full locked suites pass;
- affected performance gates pass with five runs;
- release package/checksums pass when release inventory or architecture contract changes;
- rollback remains executable;
- registry entry is updated to completed, deferred, superseded, or remeasured with evidence.

## Roadmap change control

Roadmap priority may change only when a report documents new coupling, runtime risk, ownership, compatibility, or measured maintenance evidence. A priority change cannot relax caps or bypass prerequisites. Completed entries remain as history; they are not deleted to make debt counts look smaller.

## Automated validation

`tests/architecture_modernization_roadmap_tests.rs` validates:

- all oversized modules have complete roadmap entries;
- migration orders are unique and priority candidates lead the plan;
- owners match dependency governance;
- every candidate has extraction, risk, prerequisites, rollback, and tests;
- SCC target architecture, compatibility, phases, and rollback are complete;
- the refactoring safety model covers dependency, ownership, state, IPC, performance, and rollback evidence;
- prohibited dumping modules and owner changes remain forbidden;
- roadmap tests are integrated into change selection, release gates, and package inventory.

## Required phase report

Roadmap implementation phases must include `Architecture Modernization Roadmap Impact` in addition to the existing architecture dependency and modularity sections:

- roadmap entries/waves/status changed;
- prerequisites satisfied;
- before/after graph evidence;
- ownership/state/IPC/performance impact;
- migration and rollback evidence;
- next eligible roadmap item and deferred risks.
