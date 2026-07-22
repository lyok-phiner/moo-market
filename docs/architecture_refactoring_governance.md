# Architecture Refactoring and Modularity Governance

## Purpose

Moo evolves architecture incrementally without trading runtime stability for cleaner-looking scans. Refactoring must improve cohesion, reduce unnecessary coupling, preserve owner clarity, and leave auditable before/after evidence.

The executable review inventory is `docs/architecture_modularity_registry.toml`. Dependency direction remains governed by `docs/architecture_dependency_governance.md` and `docs/architecture_dependency_registry.toml`. Ordered future extraction waves, prerequisites, SCC target architecture, and modernization entry/exit gates are governed by `docs/architecture_modernization_roadmap.md` and `docs/architecture_modernization_registry.toml`.

## Refactoring principles

- Preserve behavior before reducing size or edge count.
- Refactor one cohesive responsibility at a time with focused and full regression evidence.
- Prefer removing duplication or narrowing an existing seam over creating a new abstraction.
- Keep business rules with their registered owner; extraction does not transfer authority implicitly.
- Do not alter IPC, persistence, configuration, or public API shapes merely to simplify a graph.
- Do not move unrelated helpers into `common`, `shared`, `utils`, or `misc` dumping modules.
- Static size and coupling counts are triage signals, not sufficient reasons for mechanical movement.

## Module cohesion review

Every production file over 400 lines is inventoried with its owner, cohesive responsibility, current line count, risk, and disposition. Existing oversized files may not grow beyond their registered cap. A touched oversized file must report old/new counts and either shrink or justify why behavior-safe extraction is deferred.

Review questions:

1. Does the file have one owner and one describable responsibility?
2. Are tests mixed into production code when they can be a sibling test module?
3. Are orchestration, domain policy, I/O, formatting, and diagnostics mixed?
4. Is a helper duplicated under another owner?
5. Can a named sub-responsibility move behind a private module without widening visibility?
6. Will extraction introduce an edge, facade, synchronization point, allocation, or compatibility risk?

The highest-priority candidates are large modules whose size combines independently testable responsibilities. Size alone does not outrank wire, state-ownership, or hot-path safety.

## Dependency simplification

A refactoring may remove an edge, exception, duplicate facade, adapter leak, or helper only with before/after evidence. The evidence records:

- dependency edge and exception counts;
- known SCC membership;
- oversized production file counts;
- affected file line counts;
- duplicate implementation removed;
- public/API/IPC/state ownership impact;
- focused and full test results;
- rollback boundary.

New facade layers are prohibited unless they hide a stable owned subsystem and remove more coupling than they add. Re-export movement must not conceal dependency direction. Infrastructure adapters cannot absorb application policy, and presentation modules cannot become business authorities.

Phase-021 removes the TUI-local security formatter from `app_actions.rs` and reuses the API facade's pure `format_symbol`. This narrows duplicate formatting ownership without adding a dependency edge because `tui_application -> api_types/client API facade` was already an allowed application-facing dependency.

## Existing SCC reduction assessment

The historical daemon ↔ IPC SCC was closed in Phase-097 through lower-layer
status/event DTO ownership in `moo-daemon-models`. The executable dependency
registry now reports zero SCCs; future changes must not recreate the cycle.

Removal is worthwhile because it would make daemon application policy independent of the process contract and make IPC DTO ownership unambiguous. It is not safe as an opportunistic Phase-021 code move.

### Cost and compatibility

The v1 `IpcResponse::Status` shape serializes daemon-owned `DaemonStatus`, while daemon fanout publishes `IpcEvent`. Extracting only one direction leaves the cycle or creates duplicate status models. A direct type replacement can affect Rust public API identity and serialized compatibility even when fields appear unchanged.

Estimated cost is medium/high: inventory status/event view fields, introduce lower-layer contract view types, add explicit daemon-to-contract mapping, retain v1 fixture bytes/JSON shapes, update public re-exports and consumers, and coordinate daemon/TUI release validation.

### Safe migration path

1. Freeze representative v1 status/event compatibility fixtures and encoded-size evidence.
2. Define data-only status/event view DTOs under a lower domain/contract owner with no daemon/runtime imports.
3. Add explicit conversion from daemon internal status snapshots to the extracted DTOs.
4. Migrate `IpcResponse`/`IpcEvent` internally while proving identical v1 serialized names, fields, defaults, and ordering assumptions.
5. Move downstream consumers and public re-exports in the same coordinated release.
6. Remove `ipc_contract -> daemon`, update both registries, and prove the graph is acyclic.

Rollback is a coordinated revert to the previous daemon/TUI pair and v1 types. No SCC migration starts without a dedicated task specifying IPC Contract Impact, fixture evidence, and rollback.

## Coupling change report

Every architecture adjustment must include a `Modularity and Refactoring Impact` section containing:

- files/modules/layers/owners affected;
- old/new line counts for touched oversized files;
- dependency edges, exceptions, SCCs, and external crates before/after;
- duplicate helper/facade/adapter changes;
- cohesion benefit and why the extraction boundary is semantic;
- state/public API/IPC/config/persistence/performance impact;
- risks, rollback, and deferred follow-up;
- graph, ownership, boundary, focused, and full regression evidence.

“No graph change” is valid evidence when a local simplification removes duplicate ownership. It must be stated rather than inferred.

## Safe refactoring workflow

1. Capture clean status, baseline commit, graph counts, SCCs, and affected line counts.
2. Identify the owner and one semantic responsibility being changed.
3. Confirm compatibility and state boundaries before moving code.
4. Make the smallest reversible change; do not combine it with feature behavior.
5. Capture after evidence and explain every graph/count delta.
6. Run modularity, dependency, ownership, SCC, layer-boundary, focused component, full locked, performance, and release gates as applicable.
7. Commit only when the worktree and generated package evidence are clean.

## Automated validation

`tests/architecture_refactoring_governance_tests.rs` validates:

- dependency graph before/after comparison;
- module owner completeness and consistency;
- SCC containment and migration design;
- oversized-module inventory and non-growth caps;
- duplicate-helper removal and dumping-module prohibition;
- coupling evidence completeness;
- phase/report and release-gate integration.

It complements, and never replaces, `architecture_dependency_governance_tests`, `architecture_boundary_tests`, `daemon_tui_boundary_governance_tests`, domain/IPC governance, and full regression.

## Prohibited shortcuts

Automatic review failure:

- mechanical file splitting without a cohesive owner boundary;
- a new `common`, `shared`, `utils`, or `misc` dumping module;
- moving business policy into rendering, IPC runtime, infrastructure, or composition;
- changing IPC types without a compatibility migration design;
- hiding an edge through a facade, re-export, macro, generated file, or type alias;
- weakening tests, line caps, coupling evidence, or performance thresholds;
- claiming SCC removal when either compile-time direction remains;
- broad refactoring mixed with unrelated behavior changes.

## Required phase report

Every phase that restructures modules, moves helpers, changes visibility/re-exports, or changes dependency edges must include both `Architecture Dependency Impact` and `Modularity and Refactoring Impact`. Before/after evidence, benefit, risk, and rollback are mandatory even when the graph is unchanged.
