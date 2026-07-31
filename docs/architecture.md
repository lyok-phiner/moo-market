# moo Architecture

## Project layout

Production Rust code, Cargo metadata, examples, tests, configuration, and developer documentation live under `code/`. Phase reports live in the project-root `reports/` directory. Runtime probes under `examples/` are diagnostic clients and are not production dependencies.


## Module responsibilities

```text
api       Domain-facing types and client API.
config    Resolves typed startup configuration from defaults, TOML, then environment.
opend     Official OpenD protocol transport and request/response/push mapping.
daemon    Long-lived ownership: subscriptions, feed leases, caches, lifecycle, persistence, fanout.
ipc       Request/response/event schema, framing, sessions, and adapters to daemon services.
tui       Presentation state, user actions, rendering, and IPC event consumption.
bin       Composition roots only; wires configuration, services, tasks, and shutdown.
```

## Dependency direction

Detailed layer, module owner, external crate placement, cycle containment, and dependency-change rules are governed by `docs/architecture_dependency_governance.md` and the executable `docs/architecture_dependency_registry.toml`. Behavior-preserving refactoring, cohesion review, oversized-module caps, coupling evidence, and SCC migration planning follow `docs/architecture_refactoring_governance.md` and `docs/architecture_modularity_registry.toml`. Ordered modernization waves, candidate prerequisites, and the target SCC-free architecture follow `docs/architecture_modernization_roadmap.md` and `docs/architecture_modernization_registry.toml`.

The intended direction is:

```text
domain/api types
  <- config and OpenD adapters
  <- daemon services
  <- IPC adapters and clients
  <- TUI presentation adapters
  <- binaries
```

The TUI does not construct OpenD Proto objects. Renderers receive presentation state and do not perform IPC or mutate `App`; actions own state mutation and themes own semantic colors. Market-qualified Security display formatting is shared through `api::helpers::format_symbol`. Configuration parsing stays in `config`. The daemon binary delegates reusable orchestration to its `runtime` module and remains a small composition entry point.

## Configuration flow

```text
built-in defaults
  -> optional config/moo.toml (or MOO_CONFIG_PATH)
  -> environment overrides
  -> AppConfig validation
  -> typed core symbols and derived connection/runtime projections
  -> daemon composition
```

`AppConfig` is the single resolved configuration authority. TOML/default/environment precedence and environment reads occur in `config::app_config`; the market-qualified RS benchmark parser and core-symbol parsing each have one owner there. TUI colors are not configurable: the single Fable palette is owned by `tui::theme`. Core-symbol defaults, validation, canonicalization, and deduplication are owned by the config module. `DaemonRuntimeConfig` retains only legacy runtime settings that are not part of the TOML schema; it does not parse core symbols.

## Timeline identity and ownership

Timeline identity is always `TimelineDatasetKey` internally. The daemon `TimelineRepository` is keyed by symbol, requested trading date, interval, and session scope. IPC keyed events carry the same identity into the keyed TuiStore, and Presentation reads only the active exact key. Legacy symbol-oriented IPC remains an external compatibility surface only; it is not an internal Timeline storage or selection authority. Diagnostics retain a compatibility adapter until their repository-backed projection is migrated.

## State ownership

| State | Authority |
|---|---|
| Resolved startup configuration | `AppConfig` |
| Core-symbol configuration | `AppConfig.market_data` |
| Effective feed ownership | daemon `FeedLeaseTable` |
| Subscription intent | daemon subscription table |
| Quote/symbol cache | daemon snapshot cache |
| Watchlist membership | daemon watchlist snapshot |
| Rank request/result presentation | TUI period-rank state; source data from official protocol 3416 |
| Selected Watchlist symbol | TUI `WatchlistContext` |
| Live quote presentation | TUI rows/core quote views derived from daemon events |

## Subscription ownership model

Feed leases are keyed by symbol/feed and typed owner:

```text
FeedLeaseOwner::Session(SubscriberId)
FeedLeaseOwner::CoreSymbols
```

`FeedLeaseTable` is the sole effective feed-ownership authority. Multiple owners of the same full Security/feed key share one effective upstream subscription; different feed types remain distinct. Releasing a session removes only that session's ownership. Core symbols are neither Watchlist membership nor detail ownership.

## Quote, cache, and event flow

```text
OpenD BasicQuote push
 -> daemon push router
 -> snapshot cache update
 -> IpcEvent::SymbolViewUpdated fanout
 -> TUI live event application
 -> redraw
```

Initial core values use one cache-only `GetSymbolView` request per configured symbol. Cache reads do not acquire feed leases and do not invoke Snapshot, `GetBasicQot`, or polling. Ongoing values are push-driven.

## Watchlist, core, and rank boundaries

- Watchlist membership comes from `GetWatchlistView` and owns selected detail.
- Core symbols use daemon-owned BasicQuote leases and a separate bordered TUI panel.
- Rank is discovery-only using official US 5-minute gainers protocol 3416 with inclusive server-side Price >= USD 10 filtering.
- Only explicit `a` adds the selected rank symbol to a custom group.
- Rank rows do not acquire feeds, become detail owners, or fabricate Watchlist/live markers.

## TUI presentation architecture

Compatible symbol/price/change list-style TUI views must reuse the shared presentation layer before introducing panel-local styling. The authoritative path is:

```text
Panel state
  -> panel RenderModel
  -> src/tui/presentation
  -> themed spans/cells
  -> Ratatui renderer
```

Mandatory shared components, where applicable:

```text
presentation::list_row
presentation::selection
presentation::market_text
presentation::price_flash
presentation::spacing
```

`src/tui/theme.rs` remains the authoritative source for semantic palette and theme roles. Presentation code must not hard-code local symbol, selection, positive, negative, neutral, or flash colors.

A panel may avoid `MarketListRow` only when its rendering contract is materially incompatible, such as chart/series geometry, a fixed multi-column dashboard strip, or a complex table with incompatible cell behavior. The exception must be documented in the implementation report and code review. An exception does not permit duplicating compatible marker, theme, flash, or spacing helpers.

Required review evidence for every new list-style TUI implementation:

```text
Shared presentation component reused: YES/NO
If NO, incompatible contract:
Reason:
Duplicate presentation logic introduced: NO
Theme roles reused: YES
```

Review checklist:

```text
[ ] New market-list UI reuses src/tui/presentation where compatible.
[ ] Any presentation-framework exclusion is documented.
[ ] No semantic market colors are hard-coded locally.
[ ] No duplicate selection-marker or flash-presentation logic was introduced.
[ ] Presentation changes do not alter data ownership or subscription behavior.
```

## TUI state update flow

```text
membership load
 -> pending rows/core symbols
 -> SubscribeEvents + EnsureSymbolFeeds for Watchlist
 -> cached GetSymbolView for initial core values
 -> SymbolViewUpdated events
 -> row/core quote state update
 -> pure rendering
```

Selection uses market-qualified `Security` identity. Rank refresh is single-flight and selection reconciliation never trusts a stale index.

## Industry Detail path

The completed Industry Detail architecture and request budget are documented in `docs/industry-detail-architecture.md`. In summary, Dashboard canonical Industry selection issues typed daemon IPC; the daemon cache performs a cold/forced `Qot_GetPlateSecurity` 3205 plus one batched `Qot_GetSecuritySnapshot` 3203, while fresh cache hits issue no OpenD requests. TUI worker completion is fenced by page, canonical code, request generation, and connection generation before updating last-good presentation state.

## Persistence flow

The daemon loads persisted subscription intent during startup and persists current intent during orderly shutdown. Persistence does not own live feed state; effective subscriptions remain governed by feed leases and startup policy.

## Runtime sequence

```text
DaemonStartup::resolve
 -> defaults + TOML + environment -> AppConfig
 -> connect OpenD -> InitConnect
 -> configure/load Watchlist and persisted intent
 -> synchronously register all supported transport push receivers
 -> spawn routers and confirm PushRouters readiness
 -> market-state-gated startup acquisition/restoration
 -> register one daemon-owned BasicQuote lease per core symbol
 -> start delayed-unsubscribe drain tasks
 -> bind IPC socket

TUI startup/reconnect
 -> load Watchlist membership and groups
 -> register one event consumer for the live IPC session
 -> EnsureSymbolFeeds(BasicQuote) for visible Watchlist rows
 -> one cache-only GetSymbolView per configured core symbol
 -> apply InitialSymbolView/SymbolViewUpdated pushes

Session disconnect
 -> abort the session-owned event forwarder
 -> release only that session's feed leases
 -> retain CoreSymbols ownership and effective upstream feeds

SIGTERM/Ctrl-C
 -> stop IPC acceptance
 -> stop lifecycle-owned OpenD push router tasks
 -> signal and join each drain task, aborting after the existing timeout
 -> persist subscription intent
 -> remove the IPC socket
 -> exit cleanly
```

Push consumers are established before subscriptions that may trigger first-push packets. `start_push_routers` creates the BasicQuote receiver and every supported packet receiver synchronously before spawning tasks and returning the lifecycle-owned `PushRouters` readiness handle. Core and later IPC/session subscriptions therefore cannot precede receiver readiness. The handle prevents duplicate startup and owns router shutdown; a future OpenD reconnect must establish or retain this readiness before resubscribing.

Core registration intentionally does not call `GetBasicQot`: the initial core display comes from the daemon push cache through `GetSymbolView`, and ongoing values remain push-driven. A session owns at most one event-forwarding task; broadcast lag resumes that same consumer instead of creating a replacement.

## Compatibility layers

`MooConfig` remains a public OpenD connection value type and `DaemonRuntimeConfig::from_env` remains for runtime settings outside the unified TOML schema. Production startup does not use `MooConfig::from_env`; OpenD connection values are projected from resolved `AppConfig`.
