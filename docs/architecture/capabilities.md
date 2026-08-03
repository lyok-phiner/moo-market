# Capabilities (000S.20)

Narrow daemon capability contracts used by the IPC handler surface. Each
capability is a cohesive compile cluster returning only registered domain
contracts; no capability references daemon-core implementation types. The
registry (`docs/architecture/capability_registry.toml`) is authoritative.

## Implemented

- **ResidentManifestCapability** (moo-market-data-service): `resident_manifest_snapshot`
  — used by the resident-manifest IPC handler. Implemented by the daemon's
  thin adapter delegating to `MarketDataService` (no business logic, no cache
  duplication, no OpenD fetch, no subscription behavior).

## Planned

- StatusHealthCapability
- SubscriptionControlCapability
- MarketDataViewsCapability
- TimelineProviderCapability
- WatchlistProviderCapability
- WarmBootstrapCapability
- IndustryMarketCapability

## Migration rule

Capability migrations use **One Cluster → One Commit → Green**. A capability
moves from planned to implemented only after focused tests and compile-fanout
evidence pass (reported per phase).

## Prohibited

- God capabilities (one trait with most/all handler methods).
- `&DaemonService` in migrated handlers.
- Broad capability containers / generic service contexts.
- IPC runtime depending on daemon-core implementation types.
