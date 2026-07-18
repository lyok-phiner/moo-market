# Domain Model Governance

## Purpose

Business meaning must have one named owner. Daemon services, IPC DTOs, TUI workflows, and renderers consume domain rules; they do not independently reinterpret the same invariant or calculation.

The executable inventory is `docs/domain_model_registry.toml`.

## Model classes

| Class | Meaning | Allowed behavior |
|---|---|---|
| ValueObject | Identity or closed domain vocabulary whose equality/value semantics matter | Construction validation, canonical ordering, safe conversion, invariant queries |
| Entity | Domain data with identity or coherent business meaning | Local invariant queries and calculations based only on its own fields |
| DTO | Boundary projection/result used by API or IPC consumers | Serialization and data access only; no I/O, cache, retry, mutation authority, or orchestration |
| DomainService | Stateless rule/calculation spanning values or collections | Deterministic business calculation in its registered owner module |
| PolicyService | Runtime business decision requiring policy/config/upstream state | Owned daemon policy module; no presentation dependency |
| FeatureDomainService | Cohesive feature calculation not yet shared system-wide | Registered feature owner; callers must not duplicate its formulas |
| PresentationService | Display-only derivation from already authoritative results | Formatting, selection, movement, or ordering for presentation; cannot mutate business authority |

## Ownership layers

### Shared API domain

`src/api/types*.rs` owns shared identities, value objects, business entities, and boundary projections used across daemon/IPC/TUI.

Core examples:

- `Security` owns full market-qualified identity and canonical ordering.
- `WatchlistGroupName` owns non-empty group-name validation.
- `BasicQuote` owns current-vs-previous-close change calculations.
- `MarketSnapshotQuote` owns usable latest-price and previous-close calculations.
- `classify_constituents` owns top-gainer/top-loser classification semantics.
- `normalize_watchlist_symbol_input` owns manual symbol normalization.

### Daemon domain and policy services

Daemon modules own rules that require authoritative runtime state, OpenD observations, leases, caches, or operational policy:

- market-session policy;
- feed-lease aggregation;
- watchlist refresh diff classification;
- industry universe normalization and directional ranking.

IPC handlers delegate to these owners and do not recalculate them.

### TUI feature domain

The relative-strength feature remains a registered TUI feature domain because its engine, benchmark validation, planning, and calculation are currently consumed only by the TUI feature. Its owner modules are `tui/relative_strength/*`; renderer modules only read produced values.

Moving this feature into shared API/daemon ownership is an architecture migration, not an incidental refactor.

### Presentation derivation

The following are explicitly presentation-only and do not become upstream business authority:

- market-breadth percentages/labels derived from daemon-provided counts;
- rank movement arrows derived from successive daemon rank positions;
- ETF row ordering from daemon-provided membership and change rates;
- formatting, color selection, focus, selection, scroll, and layout.

Presentation derivation cannot issue daemon mutation except through an explicit typed action/request.

## Entity / DTO boundary

- Entities and value objects may expose deterministic invariant methods.
- DTOs carry data across API/IPC boundaries and contain no business orchestration.
- IPC envelopes reuse domain/DTO types rather than redeclaring them.
- OpenD protobuf types never become domain or IPC models.
- TUI renderer rows are presentation models and are not exported as domain truth.
- A field being serialized does not make a type a DTO if the type also owns a stable local invariant; the registry classification is authoritative.

## Business rule ownership

| Rule | Owner | Consumers |
|---|---|---|
| Full security identity/order | `api::Security` | daemon, IPC, TUI |
| Watchlist group validation | `api::WatchlistGroupName` | config, daemon, IPC, TUI |
| Basic quote change/percent | `api::BasicQuote` | daemon views, TUI stock detail |
| Market snapshot usability/change/percent | `api::MarketSnapshotQuote` | daemon market-data and industry services |
| Constituent classification | `api::classify_constituents` | daemon industry detail |
| Manual symbol normalization | `api::helpers` | TUI input workflow |
| Session decision | daemon runtime policy | startup/refresh subscription policy |
| Feed lease aggregation | daemon feed lease | sessions/features/status |
| Refresh diff classification | daemon service domain function | runtime watchlist refresh |
| Industry ranking | daemon industry monitor | IPC/TUI consumers |
| Relative strength | TUI RS calculator/engine | TUI RS feature and renderer |
| Benchmark validation/planning | TUI RS benchmark domain | TUI App/live workflow |

A new rule must be placed in exactly one owner before consumers are added.

## Shared calculation rules

1. Formulas shared across layers belong on a shared entity/value object or a registered domain service.
2. A renderer may format or choose a visual style; it may not reproduce quote, rank, breadth-source, market-session, lease, or RS formulas.
3. IPC DTOs never calculate.
4. Daemon view construction uses entity methods rather than repeating formulas.
5. TUI may parse/format daemon-provided values for presentation, but it must not recompute an authoritative daemon result.
6. Feature-local calculations are allowed only when registered with one feature owner and not duplicated elsewhere.

## Duplicate business logic detection

Executable guardrails scan for known formula fragments and forbidden calculation tokens in IPC/renderers. These source checks are not a semantic parser; code review must also compare meaning, units, ordering, validity rules, and edge cases.

Automatic review failure examples:

- `(current - previous) / previous` copied outside the registered quote entity;
- independent watchlist group validation in config/IPC/TUI;
- renderer sorting or ranking business entities;
- IPC handler implementing market-session or lease policy;
- daemon and TUI each owning an independently writable business model for the same state.

## Domain service boundary

A domain service:

- has a single named rule responsibility;
- is deterministic unless registered as a policy service;
- accepts domain values, not terminal widgets or raw protobuf messages;
- performs no hidden I/O unless it is an owning daemon policy/application service;
- has direct unit tests for normal, invalid, boundary, and deterministic ordering cases;
- is not placed in IPC handlers or renderer modules.

Application services orchestrate I/O/state around domain rules. They do not become a second formula owner.

## Model evolution policy

Every model change is classified:

| Change | Classification |
|---|---|
| Private internal refactor with identical public meaning | Internal-only |
| Additive non-serialized helper method | Source-compatible additive |
| Serialized optional field with safe default | Wire-compatible only with fixture evidence |
| Field/variant rename, removal, type/unit/default/meaning change | Coordinated breaking |
| Identity, equality, ordering, validation, or calculation change | Domain-semantic breaking even if serialization is unchanged |

Required review:

- owner and consumers;
- registry update;
- invariant and invalid-input tests;
- serialization/IPC fixture impact;
- ordering, units, timestamps, and default semantics;
- migration/rollback for breaking changes;
- daemon/TUI state ownership impact.

`docs/ipc_contract_governance.md` additionally applies to serialized IPC use.

## Registry completeness

`docs/domain_model_registry.toml` contains every public struct/enum declared in `src/api/types*.rs` plus registered domain/policy/feature/presentation services.

Adding or removing a public API model without updating the registry fails governance. New service-like public calculations (`calculate_`, `classify_`, `compute_`, `normalize_`, `plan_`, `rank_`, `resolve_`, `validate_`) must be registered with an owner.

## Required phase report

Every phase changing domain models or calculations must include `Domain Model Impact`:

- models/services added, changed, or removed;
- class and single rule owner;
- invariants/validation/identity/ordering impact;
- DTO/IPC compatibility impact;
- duplicated logic removed or introduced;
- renderer/calculation boundary impact;
- migration and fixture impact;
- tests proving normal, invalid, boundary, and compatibility behavior.
