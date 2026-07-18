# Architecture Dependency Governance

## Purpose

Moo's module graph must remain intentional as features accumulate. Dependency direction, owners, allowed exceptions, cycles, coupling, and external crate use are operational contracts rather than informal preferences.

The executable inventory is `docs/architecture_dependency_registry.toml`. Behavior-preserving module evolution, cohesion review, oversized-module caps, before/after evidence, and SCC reduction planning additionally follow `docs/architecture_refactoring_governance.md` and `docs/architecture_modularity_registry.toml`.

## Architectural layers

Moo uses dependency levels adapted to a daemon/TUI system:

```text
Composition binaries
        ↓
Presentation / IPC adapters
        ↓
Application services / client facade
        ↓
Domain types and rules
        ↓
External infrastructure adapters / foundation
        ↓
OpenD, filesystem, Unix socket, terminal
```

Infrastructure adapters implement capabilities used by application layers; they do not own business policy merely because they are lower-level. `src/bin/**` is the only composition layer and may wire lower layers without duplicating their logic.

## Dependency direction rules

Permanent prohibitions:

- domain type modules depend on no TUI, IPC runtime, daemon, OpenD, transport, protobuf, Tokio, or terminal framework;
- renderers depend on no client, config, daemon, IPC, OpenD, protobuf, transport, filesystem, or network;
- TUI production depends on no OpenD/protobuf/transport implementation;
- daemon production depends on no TUI/ratatui/crossterm implementation;
- IPC DTOs depend on no codec/session/server, runtime task, terminal, OpenD, protobuf, transport, logging, timing, or filesystem side effect;
- OpenD/transport/config infrastructure does not depend back on daemon, IPC session, or TUI;
- reusable modules do not depend on binaries;
- new cycles are prohibited.

Dependencies may point within a cohesive layer when the registry permits them. Every cross-layer edge needs a named reason and impact review.

## Module ownership

Every registered module boundary declares:

- unique name/path scope;
- layer;
- owner role;
- single responsibility;
- allowed dependencies;
- forbidden dependencies.

Ownership means approving responsibility and dependency changes, not sole authorship. A new top-level module must be registered before merge. Splitting a module requires moving its owner/rules rather than leaving an ungoverned path.

## Domain and API isolation

`src/api/types*.rs` contains public domain/view data and shared business calculations. It is the strict domain boundary.

`src/api/mod.rs` is a facade/re-export layer and `src/api/helpers.rs` owns pure display identity helpers. Historical client re-export structure does not authorize domain types to import the client or infrastructure.

Relative-strength remains a TUI feature-domain exception documented in domain governance. It may depend on shared API types but not daemon/OpenD/protobuf/transport/renderers.

## Daemon and infrastructure isolation

Daemon owns subscriptions, leases, caches, lifecycle policy, persistence, fanout, and recoverable upstream behavior. It may use OpenD/client/config/transport adapters but those adapters cannot depend back on daemon policy.

Persistence is an infrastructure mechanism called by the daemon owner; it does not become the owner of subscription intent or live state.

Only the daemon supervisor constructs `MooClient::connect`. TUI and IPC reconnect paths cannot construct an OpenD connection or supervisor.

## IPC isolation

`src/ipc/message.rs` is the data-only contract boundary. Other IPC modules are adapters that may call daemon services and use Tokio, codec, framing, and sessions.

The daemon may publish registered `IpcEvent` DTOs but must not depend on IPC codec/frame/server/session modules. This distinction prevents a contract dependency from becoming runtime inversion.

The current v1 status response reuses daemon-owned `DaemonStatus`. This is a registered historical exception, not permission for arbitrary daemon internals in DTOs.

## Cycle governance

The declared architectural graph must be acyclic after collapsing explicitly registered known strongly connected components.

Current known SCC:

```text
daemon <-> ipc_contract
```

Reason:

- `ipc_contract -> daemon`: v1 `DaemonStatus` response reuse;
- `daemon -> ipc_contract`: daemon fanout publishes v1 `IpcEvent` DTOs.

Containment:

- `message.rs` may use only read-only registered daemon status/view types;
- daemon may use only registered IPC message/event DTOs;
- daemon may not import codec/frame/server/session/handler runtime;
- no third module may join the SCC.

Long-term removal is a coordinated extraction of shared status/event view DTOs into a lower domain/contract module. This phase documents and contains the existing cycle; it does not perform a wire-sensitive migration.

Any new cycle or expansion of the known SCC is an automatic review failure.

## Coupling monitoring

Coupling is monitored through:

- top-level module dependency edges;
- imported internal layer families per source file;
- external crate placement;
- module/source file growth;
- exception count and SCC membership;
- duplicate facade/runtime dependencies.

A coupling increase requires justification when it:

- adds a new cross-layer edge;
- adds an allowed exception;
- causes a file to import three or more unrelated internal layer families;
- introduces a new external dependency or expands its allowed modules;
- moves business policy into adapters/composition/rendering;
- expands public re-export surface without an owner.

Raw counts are signals, not automatic design truth. Semantic review remains required.

## External dependency placement

Every production dependency in `Cargo.toml` has an owner, purpose, and allowed module set in the registry.

Rules:

- `prost` stays in protobuf/OpenD/build generation;
- `toml` stays in config and tests;
- `thiserror` stays in the shared error owner;
- `ratatui`/`crossterm` stay in TUI/composition/benchmark presentation;
- `tracing-subscriber` stays in composition roots;
- Tokio is allowed only in runtime infrastructure/application adapters, not pure domain types;
- adding or relocating a crate requires architecture, security, release, and performance impact review.

Cargo manifests declare direct package availability, while source-placement tests govern actual use.

## Dependency change review

Every phase that adds/removes/moves a module/import/crate must answer:

1. Which source and target modules/layers are involved?
2. Is the direction allowed by the registry?
3. Why is the dependency necessary rather than a DTO/trait/event/pure helper?
4. Does it create or expand an SCC?
5. Does responsibility or state ownership move?
6. Does IPC/public API/config/persistence compatibility change?
7. Does coupling, compile scope, binary size, CPU/RSS, task/lock/channel behavior change?
8. Which focused graph/boundary/domain/IPC/full tests prove containment?
9. What is the removal/migration plan for any temporary exception?

A dependency change with no phase impact analysis is incomplete even if it compiles.

## Preferred decoupling mechanisms

Use the smallest suitable mechanism:

- pure domain/value type in `api/types*.rs`;
- trait owned by the consumer when substituting infrastructure;
- data-only IPC DTO for process boundaries;
- immutable view snapshot rather than mutable authority sharing;
- narrow helper under the owning module;
- event/channel with explicit owner, bounds, and lifecycle;
- composition-root injection rather than global construction;
- extraction to foundation only when semantics are truly cross-cutting and policy-free.

Do not create a generic “common” dumping ground or relocate code solely to make a static check pass.

## Automated validation

`tests/architecture_dependency_governance_tests.rs` validates:

- registry/module/layer ownership completeness;
- declared graph edges and cycle containment;
- forbidden source dependencies;
- TUI/daemon/domain/IPC isolation;
- external dependency registration and placement;
- phase/report and release-gate integration.

Existing suites remain mandatory:

- `architecture_boundary_tests`
- `daemon_tui_boundary_governance_tests`
- `domain_model_governance_tests`
- `ipc_contract_governance_tests`
- `tui_architecture_tests`

Static source scanning is a guardrail, not a Rust name resolver. Review must inspect semantics, aliases, re-exports, generated code, feature gates, and trait implementations.

## Prohibited shortcuts

Automatic review failure:

- new or expanded unregistered SCC;
- domain import of runtime/presentation/infrastructure;
- renderer I/O/IPC/daemon/OpenD access;
- daemon import of TUI/terminal implementation;
- infrastructure import of daemon/TUI policy;
- IPC DTO runtime side effects or transport ownership;
- new module/crate/exception without owner and reason;
- dependency inversion hidden through re-export, type alias, macro, build script, or generated file;
- weakening boundary tests to allow a feature;
- moving business logic to composition or a generic common module.

## Required phase report

Every phase touching modules, imports, re-exports, traits, crates, features, build generation, IPC, daemon/TUI boundaries, domain types, persistence, or composition must include `Architecture Dependency Impact`:

- modules/layers/owners affected;
- dependency edges added/removed and reasons;
- cycle/SCC impact;
- coupling/external crate impact;
- responsibility/state/boundary impact;
- exceptions and removal plan;
- focused graph/boundary/full test evidence.
