# State Ownership Governance

## Purpose

This document is the permanent registry and review contract for mutable state. Every mutable state or cache has exactly one writer authority. Values may be copied across IPC for transport and retained by the TUI for presentation, but those copies do not become upstream authority.

Permanent update direction:

```text
OpenD -> Daemon owner -> typed IPC DTO -> TUI App presentation state -> Renderer (&App)
```

A user action travels in the opposite direction only as a typed command/request. It does not make the TUI the owner of daemon or OpenD state.

## Definitions

- **Business state:** authoritative market, watchlist, subscription, connection, session, cache, ranking, or calculation state whose mutation affects system behavior.
- **Transport state:** immutable DTO values while crossing IPC. DTOs contain data only and have no methods that fetch, mutate, cache, retry, rank, or render.
- **Presentation state:** a TUI-owned snapshot, loading/error marker, formatted value, or display-only derivation. It may be replaced only by the TUI App main thread and cannot mutate daemon authority except by issuing a typed request.
- **UI state:** selection, focus, page, layout, scroll, modal, and status-display state. UI state is TUI-owned and is not business authority.
- **Renderer:** a function/module that reads `&App` or immutable view values and emits terminal widgets. Renderers own no business state and perform no business writes.
- **Cache:** retained data used to avoid acquisition or calculation. Every cache requires an owner, key, bound, freshness policy, invalidation policy, and disposal point.

## Core state ownership inventory

Every row has one and only one owner/writer. `None` means deliberately uncached, not unspecified.

| State | Class | Owner | Writer | Reader | Lifetime | Refresh Source | Cache Policy | Invalidation Strategy |
|---|---|---|---|---|---|---|---|---|
| Watchlist remote membership | Business | OpenD, mediated by `DaemonService` | Daemon watchlist mutation/refresh service | Daemon; TUI through IPC snapshot | Remote group lifetime | OpenD custom-group APIs | Daemon TTL snapshots only; TUI copy is presentation state | Successful mutation, force refresh, TTL expiry, reconnect generation, or daemon restart |
| Quote | Business | `DaemonService::Inner::snapshots` | Daemon push router and explicit daemon refresh | Daemon views; TUI through IPC/events | Daemon process/generation | OpenD BasicQuote snapshot/push | Daemon `SnapshotCache`; TUI retains current presentation rows only | New quote replaces by `Security`; daemon restart/generation rebuild; feed policy governs refresh |
| Market Breadth | Business result + presentation snapshot | Daemon request service | Daemon OpenD adapter/service | TUI `MarketBreadthWorkflow` and renderer | Daemon response; TUI snapshot until refresh/error | Typed `GetMarketBreadth` IPC request backed by OpenD | No daemon long-lived breadth cache; TUI retains last result for stale presentation | Successful refresh replaces; repeated failure marks stale; TUI exit drops |
| Rank | Business result + presentation snapshot | Daemon period-rank service | Daemon service | TUI `PeriodRankWorkflow` and renderer | Result until next refresh | Typed rank IPC request backed by OpenD | TUI retains latest result and previous ranks only for display movement | Successful refresh replaces; error marks last result stale; TUI exit drops |
| Industry | Business result | `DaemonService::us_industry_monitor` and `industry_detail_cache` | Daemon industry services | IPC clients; TUI presentation workflows | Daemon process; entries TTL-bound | OpenD plate universe/snapshots/detail requests | Bounded daemon TTL/stale-if-error caches | TTL/stale TTL, force refresh, generation mismatch, LRU bound, daemon exit |
| ETF | Business membership from OpenD; presentation ranking in TUI | Daemon for membership/quotes; TUI App for display derivation | Daemon updates source snapshots; TUI App replaces `EtfMarketState` | TUI renderer and RS planner | Daemon process plus TUI session copy | Watchlist group membership and quote IPC/events | TUI quote map is presentation-only and bounded by current ETF membership | Membership refresh prunes/replaces; quote event replaces by security; TUI exit |
| Subscription | Business/resource authority | `DaemonService::Inner::table` and `feed_leases` | Daemon subscription/lease service | Daemon status; TUI receives counts/acks only | Daemon process; owner/session edges have narrower lifetimes | Typed IPC intent plus daemon startup policy | Persisted intent is not active authority; active tables are daemon-only | Last owner/session release, delayed drain, reconnect restore, shutdown |
| Connection | Resource authority | Daemon OpenD supervisor and `SupervisedOpendClient` | Daemon supervisor | Daemon services; TUI receives `DaemonStatus` copy | One OpenD generation within daemon process | OpenD connect/handshake/reconnect | No TUI connection object; current daemon client slot only | Generation replacement, disconnect, supervisor clear, shutdown |
| Session | Resource authority | IPC accepted-session task; TUI live worker owns only its local client lifetime | Owning daemon/TUI session controller | Session tasks and status diagnostics | One IPC connection | Socket accept/connect/reconnect | No persisted session; no TUI OpenD session | EOF/error/cancel/drop closes tasks and releases session resources |
| Cache | Resource state | Cache-specific daemon service or explicitly listed TUI presentation feature | Named cache owner only | Owner-provided read API | See cache registry | See cache registry | Every cache is bounded or cardinality-bound and has freshness semantics | See cache registry; owner drop is final invalidation |
| Selection | UI | TUI `App` main thread | TUI App action handling | Renderer and action routing | TUI page/session | User input plus reconciliation with current rows | No business cache | Clamp/reset on data/page/focus change; TUI exit |
| UI State | UI | TUI `App` main thread | TUI App action/result application | Renderer | TUI process/page/modal | User input and typed worker results | Preferences persist only approved fields | Page close, modal close, generation replacement, process exit |

## Cache registry

| Cache | Owner | Writer | Reader | Lifetime | Key / Bound | Refresh Source | Cache Policy | Invalidation Strategy |
|---|---|---|---|---|---|---|---|---|
| `SnapshotCache` | Daemon service | Quote push/refresh paths | Daemon symbol/watchlist views | Daemon process | `Security`; current universe/feed cardinality | OpenD BasicQuote | Latest value per security | Replace on quote; drop on daemon exit |
| `order_books` | Daemon service | Order-book push/refresh paths | Daemon view APIs | Daemon process | `Security`; active/requested symbols | OpenD order book | Latest snapshot | Replace on update; feed release/restart may make unavailable; drop on exit |
| `ticker_cache` | Daemon service | Ticker push/refresh paths | Daemon view APIs | Daemon process | `Security`; active/requested symbols | OpenD ticker | Latest bounded upstream result | Replace on update; feed lifecycle and daemon exit |
| `candles_cache` | Daemon service | Candle request path | Daemon candle view | Daemon process | `(Security, KlinePeriod)`; requested keys | OpenD history/request result | Latest request result | Refresh-on-miss/current-date policy; replace; daemon exit |
| `KlineCache` | Daemon service | K-line history and push router | Daemon IPC K-line views | Daemon process | `(Security, KlinePeriod)`, max 1000 candles/key | OpenD history and UpdateKL | Bounded normalized series | Upsert same time key; evict oldest beyond bound; daemon exit |
| `TimelineRepository` | Daemon timeline service | Timeline baseline/incremental acquisition | Daemon keyed Timeline IPC views | Daemon process | `TimelineDatasetKey` (symbol, requested date, interval, session scope) | OpenD timeline | Complete keyed dataset with generation/revision/status | Exact-key replacement/merge; dataset lifecycle and daemon exit |
| `CustomGroupCache` | Daemon watchlist service | Group-list fetch | Watchlist validation/group APIs | Daemon process | One group list | OpenD custom groups | 30-second configured TTL | TTL expiry, force refresh, successful mutation, explicit invalidation, exit |
| `GroupMembershipCacheEntry` | Daemon watchlist service | Membership fetch | Watchlist group/member APIs | Daemon process | Group name; group cardinality | OpenD group securities | TTL per entry | TTL expiry, mutation/refresh replacement, exit |
| `IndustryDetailCache` | Daemon industry service | Industry detail loader | IPC industry detail handler | Daemon process | Industry code; max 32 entries | OpenD industry detail | 7-second fresh + 1-hour stale-if-error; LRU | Force refresh, TTL/stale TTL, generation usability check, LRU, exit |
| `UniverseCache` | Daemon `UsIndustryMonitor` | Plate-universe loader | Industry ranking refresh | Daemon process | One `US_INDUSTRY` key | OpenD plate set | 7-day fresh, 30-day stale-if-error, max 1 | TTL/stale TTL or daemon exit |
| `UsIndustryMonitor` result cache | Daemon `UsIndustryMonitor` | Ranking refresh | IPC industry ranking handler | Daemon process | One result | Daemon calculation from OpenD snapshots | 7-second TTL; failed refresh retains prior but does not publish it as fresh | TTL refresh; successful replacement; daemon exit |
| `RateLimitState` | Daemon rate-limit subsystem | Daemon request paths | Daemon request admission/diagnostics | Daemon process | Group/request identity; bounded by observed groups | Daemon request outcomes and retry timing | Control-state cache with explicit retry eligibility, snapshot retention, and generation fences | Successful response, retry eligibility transition, connection/generation change, daemon exit |
| `TtlCache` | Constructing daemon feature | Constructing feature only | Owner-provided API | Owner lifetime | Policy-defined `max_entries` | Owner loader | `found_ttl`, `not_found_ttl`, optional `stale_if_error` | TTL, LRU bound, owner drop |
| `BenchmarkSeriesCache` | TUI App RS feature | TUI App main thread | RS planner/engine/renderer diagnostics | TUI live/plan lifetime | Required benchmark securities | Typed daemon K-line IPC results | Presentation/derived feature cache with request generation and retry state | Plan diff removes obsolete entries; new generation/loading/error replacement; TUI exit |
| `industry_detail_last_good` | TUI App | TUI App after accepted detail result | Detail page restoration | TUI process | Industry code; visited industries | Accepted daemon IPC result | Last-good presentation snapshot only; never authoritative | Accepted newer result replaces; TUI exit |
| `EtfMarketState::quotes` | TUI App | TUI App after quote event | ETF display derivation | TUI process/current membership | ETF `Security`; bounded by membership | Daemon quote IPC/events | Presentation quote map | Membership replacement/pruning, quote replacement, TUI exit |
| `core_quotes` | TUI App | TUI App after typed symbol view/event | Core-symbol renderer | TUI process/current configured core set | Configured core securities | Daemon cached symbol view/events | Presentation quote views | Core-set reconciliation, event replacement, TUI exit |
| `PeriodRankWorkflow::previous_successful_ranks` | TUI App | TUI App on accepted rank success | Display movement derivation | TUI process | Current result securities | Accepted daemon rank result | Display-only prior-success baseline | Replaced atomically on success; TUI exit |
| `BenchmarkPickerState` | TUI App RS interaction | App action handler | Benchmark picker renderer | Modal lifetime | Selected subject and ordered ETF items | Selected Watchlist subject and benchmark config | Temporary interaction state only | Apply/cancel closes modal; subject/group/session transition or TUI exit |

## State declaration registry

The executable governance test requires every production public type whose name ends in `State`, `Workflow`, `Cache`, or `Snapshot` to be declared here before merge. This is the automatic “new state must declare owner” gate.

| Declaration | Owner | Writer | Lifetime | Freshness / invalidation |
|---|---|---|---|---|
| `BasicQuoteFeedPolicyState` | Daemon feed-lease service | Daemon service | Request observation | Recomputed from current lease/cache state |
| `MarketSessionState` | Daemon runtime policy | Daemon policy evaluation | One decision | Recomputed from authoritative market state/policy |
| `RateLimitState` | Daemon rate-limit subsystem | Daemon request paths | Daemon process | Retry eligibility and generation replacement |
| `RateLimitStateSnapshot` | Daemon request timeline | Daemon timeline recorder | Diagnostic snapshot | Replaced by newer observation |
| `SnapshotCache` | Daemon service | Daemon quote paths | Daemon process | Latest quote replacement |
| `OpenDConnectionState` | Daemon supervisor | Daemon supervisor | Daemon process/generation | Explicit connection transition |
| `IndustryDetailCacheState` | Daemon industry cache | Cache lookup | One cache outcome | Recomputed per lookup |
| `IndustryDetailCache` | Daemon industry service | Daemon loader/cache | Daemon process | TTL/stale/LRU/force refresh |
| `CustomGroupCache` | Daemon watchlist service | Daemon group loader | Daemon process | TTL/mutation/force refresh |
| `UniverseCache` | Daemon `UsIndustryMonitor` | Daemon universe loader | Daemon process | TTL/stale-if-error/max-one/drop |
| `KlineCache` | Daemon service | K-line paths | Daemon process | Upsert/oldest eviction/drop |
| `CacheMetricsSnapshot` | Cache metrics owner | Cache metrics recorder | Diagnostic snapshot | Replaced by newer snapshot |
| `TtlCache` | Constructing daemon feature | Constructing feature | Owner lifetime | Policy TTL/LRU/drop |
| `ScreenState` | TUI App | TUI App main thread | TUI process | Startup/reload result transitions |
| `PeriodRankPanelState` | TUI App rank workflow | TUI App main thread | TUI process | Refresh success/error/stale |
| `PeriodRankWorkflow` | TUI App | TUI App main thread | TUI process | Accepted rank refresh |
| `GraphicsChartState` | TUI App | TUI graphics panel/runtime | TUI process; per panel | Render-key changes, symbol/size/backend changes, TUI exit |
| `GraphicsRuntime` | TUI App | Graphics worker plus UI result application | TUI process; worker lifetime | Generation replacement, slot clear, worker shutdown |
| `SlotState` | GraphicsRuntime | GraphicsRuntime UI result application | One Top-4 slot for the TUI process | Generation/key replacement, slot clear, runtime shutdown |
| `EtfMarketState` | TUI App | TUI App main thread | TUI process | Membership/quote reconciliation |
| `CanonicalCandleSnapshot` | `moo-domain` (candle_transport) | Daemon candle service (`service_market_data_candles`) | TUI data store (`data/store.rs`) via IPC event | Per IPC snapshot; TUI keeps per-symbol state keyed by dataset identity | OpenD kline history + live min3 | Generation/revision fenced store per symbol | Symbol rebind, universe transition, session rollover |
| `StaticRepositoryState` | Daemon static-metadata repository (`static_metadata.rs`) | Repository mutations (`apply_mutation`) and refresh flow | Daemon status/view + TUI static-metadata reads | Daemon process | Explicit refresh/mutation commands | In-memory L1 over persisted L2 | Persist failure keeps fresh L1; cooldown expiry |
| `StaticMetadataSnapshot` | Daemon static-metadata repository | Repository mutations/refresh | TUI (IPC static metadata views) | Snapshot value per request | Rebuilt on accepted revision advance | Immutable snapshot per revision | Superseded by newer accepted revision |
| `PersistenceHealthSnapshot` | Daemon static-metadata repository (`persistence_health()`) | Computed on demand from repository state | Daemon diagnostics + TUI persistence-health indicator | Per call | Derived from current repository state | None (computed) | Recomputed on every read |
| `PriceFlashState` | TUI App | TUI App main thread | TUI process | Timed expiry/new quote |
| `MarketBreadthState` | TUI App breadth workflow | TUI App main thread | TUI process | Refresh success/failure/stale |
| `MarketBreadthWorkflow` | TUI App | TUI App main thread | TUI process | Scheduled refresh/result |
| `IndustryMonitorState` | TUI App industry workflow | TUI App main thread | TUI process | Refresh result/stale |
| `IndustryMonitorWorkflow` | TUI App | TUI App main thread | TUI process | Scheduled refresh/result |
| `LiveRowState` | TUI App view model (`model_watchlist.rs`) | TUI App model builder | Current model | Rebuilt/replaced from accepted data |
| `WidgetState` | TUI RS curve widget (`tui/rs_widget`) | Widget owner (App main thread) | TUI process | `set_buffer()`, `clear()`, `mark_resize()`/`clear_resize()`, TUI exit |
| `WatchlistWidgetState` | TUI RS watchlist widget (`tui/rs_watchlist`) | Widget owner (App main thread) | TUI process | `set_result()`, `clear()`, TUI exit |
| `CurveDashboardState` | TUI curve dashboard widget (`tui/curve_widget`) | Widget owner (App main thread) | TUI process | `set_data()`, `clear()`, TUI exit |
| `DataState` | TUI App view model (`model_watchlist.rs`) | TUI App model builder | Current model | Rebuilt/replaced from accepted data |
| `GroupPickerState` | TUI App (`model_picker.rs`) | TUI App main thread | Picker/TUI lifetime | Group refresh/action/close |
| `ChartSymbolPickerState` | TUI App (`model_picker.rs`) | TUI App main thread | Picker/TUI lifetime | Apply/cancel/slot retarget |
| `ChartViewState` | TUI App (`chart_view.rs`) | TUI App main thread (set_security_for / switch_active) | Slot renderers + pickers | TUI process | Watchlist reconcile, explicit bind/switch | None (authoritative binding state) | Symbol rebinding via reconcile |
| `CandleChartUniverse` | `moo-domain` (`candle_transport.rs`) | TUI App main thread via single `transition()` reconcile | Candle resources + live session restarts | Generation-fenced desired set | Watchlist ∪ bound slots | Per-symbol generation fence | Transition diff (add/remove), symbol rebind |

| `WatchlistMembershipSnapshot` | TUI App membership workflow | TUI App after fenced IPC result | TTL/current group | TTL, group/generation/reconnect/mutation |
| `WatchlistMembershipState` | TUI App membership workflow | TUI App main thread | TUI process | Explicit loading/ready/stale/error transitions |
| `IndustryDetailLoadState` | TUI App detail workflow | TUI App main thread | Detail page | Request result/page close |
| `IndustryDetailPageState` | TUI App | TUI App main thread | Detail page | Selection/request/generation/page close |
| `StockDetailLoadState` | TUI App detail workflow | TUI App main thread | Stock page | Request/event/page close |
| `StockDetailPageState` | TUI App | TUI App main thread | Stock page | Symbol/request/generation/page close |
| `LiveEventDiagnosticsSnapshot` | TUI diagnostics | TUI diagnostics owner | Diagnostic snapshot | Replaced by newer observation |
| `DataIntegritySnapshot` | TUI data-integrity owner | TUI data-integrity recorder | Diagnostic snapshot | Session generation/new observation |
| `BenchmarkMembershipState` | TUI RS planner | TUI App main thread | Validation attempt | Membership generation replacement |
| `BenchmarkRetryState` | TUI benchmark cache | TUI App main thread | Cache entry | Success/terminal error/backoff expiry |
| `BenchmarkSeriesCache` | TUI App RS feature | TUI App main thread | Plan/session | Plan diff/generation/retry/drop |
| `TraceWriterState` | TUI diagnostics | TUI main thread (TraceWriter) | TUI process; trace session | Reset per stdout write/flush interval; no business state |

## Enforced rules

1. A business state has one named owner and one writer authority.
2. Daemon and TUI may hold the same value only as authority plus presentation copy; the TUI copy cannot perform upstream mutation directly.
3. Renderer modules do not declare state/cache/workflow types, accept `&mut App`, call IPC, or contain daemon/OpenD authority.
4. IPC DTO declarations contain data only. Business calculation, caching, retry, I/O, and rendering logic belong outside `ipc/message.rs`.
5. Every cache appears in the cache registry and declares owner, writer, lifetime, refresh source, policy, and invalidation.
6. TUI stores no `MooClient`, `SupervisedOpendClient`, `SubscriptionTable`, `FeedLeaseTable`, or daemon market cache.
7. State updates flow from owner to immutable snapshot/DTO to TUI App to renderer. A renderer never sends a command.
8. Display-only derivation (formatting, percentages, row sorting, movement arrows, selection reconciliation) cannot write daemon state. Mutations require an explicit typed IPC command and authoritative refresh/fence.
9. Selection, focus, layout, scroll, modal, and page state are valid TUI-owned UI state.
10. A new production state/cache/workflow/snapshot declaration must be added to this registry and must add lifecycle/invalidation tests appropriate to its class.

## Required phase-report section

Every future phase report must include `State Ownership Impact` and answer:

- Was business state added or changed?
- Who is the single owner and writer?
- Was a cache added or changed, and what is its invalidation policy?
- Is any value duplicated across daemon/TUI, and if so why is the TUI copy presentation-only?
- Did the refresh/update direction change?
- Did any state lifetime, generation, persistence, or disposal path change?

A missing answer is a governance failure, not “not applicable” by omission.
