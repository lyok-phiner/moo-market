# moo Architecture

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

The intended direction is:

```text
domain/api types
  <- config and OpenD adapters
  <- daemon services
  <- IPC adapters and clients
  <- TUI presentation adapters
  <- binaries
```

The TUI does not construct OpenD Proto objects. Renderers receive presentation state and do not perform IPC or mutate `App`. Configuration parsing stays in `config`. The daemon binary delegates reusable orchestration to its `runtime` module and remains a small composition entry point.

## Configuration flow

```text
built-in defaults
  -> optional config/moo.toml (or MOO_CONFIG_PATH)
  -> environment overrides
  -> AppConfig validation
  -> typed core symbols and derived connection/runtime projections
  -> daemon composition
```

`AppConfig` is the single resolved configuration authority. Core-symbol defaults, parsing, validation, canonicalization, and deduplication are owned by `config::app_config`. `DaemonRuntimeConfig` retains only legacy runtime settings that are not part of the TOML schema; it does not parse core symbols.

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

Multiple owners share one effective upstream subscription. Releasing a session removes only that session's ownership. Core symbols are neither Watchlist membership nor detail ownership.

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

## Persistence flow

The daemon loads persisted subscription intent during startup and persists current intent during orderly shutdown. Persistence does not own live feed state; effective subscriptions remain governed by feed leases and startup policy.

## Startup and shutdown lifecycle

`moo-daemon.rs` is the composition entry point. `DaemonStartup::resolve` resolves configuration and runtime projections. `DaemonStartup::run` connects OpenD, initializes services, restores intent, acquires startup/core feeds, starts push and delayed-unsubscribe tasks, then starts IPC. Shutdown signals tasks, persists subscriptions, removes the IPC socket, and completes cleanly.

## Compatibility layers

`MooConfig` remains a public OpenD connection value type and `DaemonRuntimeConfig::from_env` remains for runtime settings outside the unified TOML schema. Production startup does not use `MooConfig::from_env`; OpenD connection values are projected from resolved `AppConfig`.
