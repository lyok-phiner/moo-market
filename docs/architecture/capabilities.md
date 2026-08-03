# Capabilities (000S.20)

Narrow daemon capability contracts used by the IPC handler surface. Each
capability is a cohesive compile cluster returning only registered domain
contracts; no capability references daemon-core implementation types. The
registry (`docs/architecture/capability_registry.toml`) is authoritative.

## Implemented

- **ResidentManifestCapability** (moo-market-data-service): `resident_manifest_snapshot`
  — used by the resident-manifest IPC handler. Implemented by the daemon's
  thin adapter delegating to `MarketDataService` (no business logic, no cache
  duplication, no OpenD fetch, no subscription behavior). (000S.20)
- **StatusHealthCapability** (moo-daemon-core): `status` — used by the
  GetStatus IPC handler; `opend_status` belongs to the watchlist cluster and
  `record_ipc_request` is dispatch accounting, neither absorbed. (000S.21)
- **SubscriptionControlCapability** (moo-subscription-runtime):
  `subscribe`, `subscribe_events`, `remove_subscriber`,
  `ensure_symbol_feeds_for`, `release_symbol_feeds_for`,
  `add_interests_for_subscriber`, `unsubscribe` — used by the subscription
  handler and the session's subscription operations; thin daemon-core adapter
  (relay adapts the daemon lease channel to the runtime lease contract;
  `DaemonEvent::Ipc` is never constructed). Market-data/timeline reads
  (GetSnapshot, WatchTimelineByKey/UnwatchTimelineByKey guards) were relocated
  to the feed-views cluster rather than absorbed. (000S.22)
- **WatchlistCapability** (moo-daemon-core): the watchlist/configured-groups
  cluster (19 methods) — snapshots/views, membership publication + commits,
  OpenD group discovery/securities, configured custom-group mutation/reorder/
  set, runtime refresh. `opend_connection_generation()` exposes only the
  generation (the sole watchlist-cluster use of `opend_status`, per the S21
  decision). Market-data reads (GetSymbolView, GetWatchlistMarketDataView)
  were relocated to the feed-views cluster rather than absorbed. Thin
  daemon-core adapter. (000S.23)
- **MarketDataViewsCapability** (moo-market-data-service): `symbol_view`,
  `get_watchlist_market_data_view` — exactly the two handlers relocated from
  the Watchlist cluster in 000S.23, now migrated off `&DaemonService`.
  Returns registered domain contracts only (SymbolView,
  WatchlistMarketDataView). Thin daemon-core adapter. (000S.24)
- **TimelineProviderCapability** (moo-market-data-service): `timeline_view`,
  `timeline_snapshot_by_key` — the timeline IPC cluster (GetTimelineView/
  GetTimelineSnapshot/ResyncTimeline + ByKey variants + Watch/UnwatchTimeline-
  ByKey lifecycle). The ByKey lifecycle arms additionally receive the
  SubscriptionControlCapability for lease coordination (ensure/release
  SymbolFeeds belong to the subscription cluster per 000S.22). Registered
  domain contracts only (TimelineView, TimelineSnapshot, TimelineDatasetKey).
  Thin daemon-core adapter. (000S.25)
- **WarmBootstrapCapability** (moo-daemon-core): the warm-bootstrap pilot's own
  cluster — warm-cached symbol/timeline/candles reads + warm-bootstrap
  accounting (attempt/fallback/success). The handler additionally receives the
  WatchlistCapability (membership publication/snapshot/view) and the
  StatusHealthCapability (daemon status) via bounded multi-capability
  injection; the warm-bootstrap capability absorbs no watchlist/status logic.
  (000S.26)

- **IndustryMarketCapability** (moo-daemon-core): `us_industry_movers`,
  `get_rise_fall_distribution` — the industry-movers and market-breadth IPC
  handlers. Registered domain contracts only (UsIndustryDirectionalRankings,
  MarketBreadthSnapshot). Thin daemon-core adapter. (000S.27)

All 8 capabilities are implemented. The workspace-wide full/full-fast
validation checkpoint is a separate phase after the final micro migration; it
must not be combined with a micro migration.

## Migration rule

Capability migrations use **One Cluster → One Commit → Green**. A capability
moves from planned to implemented only after focused tests and compile-fanout
evidence pass (reported per phase). Micro-migration phases run focused
package/cluster validation only; the workspace-wide full/full-fast gate is
deferred to the capability-migration checkpoint phase. Implemented
capabilities require complete provenance (migration_phase, implementation_commit
as a real git object, implemented_date, evidence_report) in the registry.

## Prohibited

- God capabilities (one trait with most/all handler methods).
- `&DaemonService` in migrated handlers.
- Broad capability containers / generic service contexts.
- IPC runtime depending on daemon-core implementation types.
