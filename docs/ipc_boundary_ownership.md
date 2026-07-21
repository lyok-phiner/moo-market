# IPC Boundary Ownership Audit

## Scope and decision

Phase-047 audits the current IPC v1 boundary. It makes no request, response,
event, JSON, frame, error-text, handler-routing, TUI-flow, or OpenD protocol
change. `src/ipc/message.rs` remains one deliberately cohesive v1 contract
module; this audit does **not** authorize splitting or relocating it.

The authoritative wire registry remains `docs/ipc_contract_registry.toml` and
the compatibility policy remains `docs/ipc_contract_governance.md`. The
registries are executable: `ipc_contract_governance_tests` requires every
variant in this document's contract owner to remain registered.

## Boundary owners

| Boundary concern | Owner | Source of authority | Explicit non-owner |
|---|---|---|---|
| Serialized request, response, and event declarations | IPC contract maintainers | `src/ipc/message.rs` | daemon policy, TUI rendering, OpenD protobuf adapters |
| JSON encoding and decoding | IPC runtime maintainers | `src/ipc/codec.rs` | DTOs and daemon |
| Length-prefix framing and disconnect classification | IPC runtime maintainers | `src/ipc/frame.rs` | DTOs, handlers, and TUI workflows |
| Unix listener, session lifetime, outbound queue, event forwarders, cleanup | IPC runtime maintainers | `src/ipc/server.rs`, `src/ipc/session.rs` | daemon business services |
| Request intent and response/event consumption | IPC client/TUI | `src/tui/ipc*.rs`, client helpers | DTO declarations and daemon authority |
| Query/mutation execution, cache, subscriptions, refresh, persistence, and errors before adaptation | daemon services | `src/daemon/**` | handlers and DTOs |
| Request-to-service adaptation and v1 response selection | IPC runtime maintainers | `src/ipc/handlers*.rs` | daemon services and TUI |
| OpenD protobuf/protocol mapping | OpenD adapter maintainers | `src/opend/**`, `src/proto/**` | IPC contract and TUI |

`request_id` is caller-supplied correlation data. The handler copies it to the
terminal v1 response variant where that variant already has a `request_id`;
it is not a daemon state key or a protocol-version negotiation mechanism.

## Request ownership matrix

All requests are client-owned intent. `kind` and event relationship are the
v1 registry classifications, not authorization for a client to mutate daemon
state without the daemon handler.

| Request family / handler owner | Client-owned request variants | Daemon capability reached | Kind / event relationship |
|---|---|---|---|
| Subscription adapter (`handlers_subscriptions.rs`) | `Subscribe`, `Unsubscribe`, `GetSnapshot`, `EnsureSymbolFeeds`, `ReleaseSymbolFeeds` | subscriber interests, snapshot reads, session feed leases | mutations except `GetSnapshot`; feed ensure may produce events |
| Feed-view adapter (`handlers_feed_views.rs`) | `GetOrderBookView`, `GetTickerView`, `GetCandlesView`, `GetTimelineView`, `GetMarketDataView` | daemon cache/view projection and history-on-cache-miss policy | query / no event relationship |
| Status adapter (`handlers_status.rs`) | `GetStatus` | daemon status projection | query / no event relationship |
| K-line adapter (`handlers_kline.rs`) | `EnsureRelativeStrengthK1m` | K1m readiness/subscription operation | mutation / response plus scoped K-line events |
| Session protocol (`session.rs`) | `SubscribeEvents` | session event forwarder registration | query / response plus best-effort events |
| Legacy custom-group adapter (`handlers_custom_groups.rs`) | `RefreshWatchlist`, `AddToWatchlist`, `RemoveFromWatchlist`, `ListCustomGroups`, `GetCustomGroupSymbols`, `AddSymbolsToCustomGroup`, `RemoveSymbolsFromCustomGroup`, `SetCustomGroupSymbols`, `MoveWatchlistItem` | watchlist refresh, remote custom-group reads/mutations, serialized reorder | refresh/mutations except list/get; no declared event relationship |
| Watchlist foundation adapter (`handlers_watchlist.rs`) | `GetWatchlist`, `GetWatchlistView`, `GetSymbolView`, `GetWatchlistMarketDataView`, `GetWatchlistGroups`, `GetWatchlistGroupsFromOpend`, `GetWatchlistSecurities`, `ModifyWatchlist`, `GetConfiguredWatchlistGroup`, `GetConfiguredWatchlistSecurities`, `ModifyConfiguredWatchlist` | snapshot/view projection, remote group/member read, membership publication, configured mutation | queries except both modify requests; no declared event relationship |
| Market-data adapters | `GetUsFiveMinuteGainers`, `GetUsIndustryMovers`, `GetMarketBreadth` | daemon rank, industry, and breadth reads | query / no event relationship |

The exhaustive dispatcher in `src/ipc/handlers.rs` remains the sole routing
owner. Family handlers reject an out-of-family enum only as an internal
programming invariant; clients cannot select that path through the dispatcher.

## Response ownership matrix

Every response is daemon-originated. The named handler family selects the
existing v1 variant after calling the daemon; it does not define domain policy
or manufacture successful empty data from an error.

| Response family | Daemon-owned response variants | Adapter/producer boundary |
|---|---|---|
| Subscription and snapshots | `SubscribeAck`, `SubscribeError`, `UnsubscribeAck`, `UnsubscribeError`, `GetSnapshotResult`, `GetSnapshotError`, `SymbolFeedsAck`, `SymbolViewError` | subscription adapter; `SymbolViewError` is also retained by legacy refresh behavior |
| Session/protocol | `EventsSubscribed`, `ConnectionError` | session; connection misuse remains a v1 session response |
| Legacy market pushes | `MarketDataSnapshot`, `MarketDataUpdate` | session lease / existing v1 push compatibility |
| Status and cached views | `Status`, `WatchlistSnapshot`, `WatchlistView`, `SymbolView`, `OrderBookView`, `TickerView`, `CandlesView`, `TimelineView` | status, watchlist, and feed-view adapters |
| K-line history | `KlineHistory`, `KlineHistoryError` | K-line adapter |
| Generic market-data views | `MarketDataViewResult`, `WatchlistMarketDataViewResult`, `MarketDataViewError` | feed-view, watchlist, rank, industry, and breadth adapters |
| Legacy watchlist mutation | `RefreshWatchlistAck`, `WatchlistModifyAck`, `WatchlistError` | custom-group/watchlist adapters |
| Legacy custom-group | `CustomGroups`, `CustomGroupSymbols`, `CustomGroupMutation`, `CustomGroupSet`, `WatchlistReordered`, `CustomGroupError` | custom-group adapter |
| Watchlist foundation | `WatchlistGroupsResult`, `WatchlistGroups`, `WatchlistSecurities`, `WatchlistModified`, `ConfiguredWatchlistGroup` | watchlist adapter |
| Market summaries | `UsFiveMinuteGainersResult`, `UsIndustryDirectionalRankings`, `MarketBreadth` | rank, industry, and breadth adapters |

The v1 operation-specific message-bearing error variants are deliberately
stable. A handler converts a daemon `MooError` to the established response
family's `message: error.to_string()` only at this outer adapter boundary.
`UnsupportedCapability` and `OpenDRejected` remain typed inside daemon/OpenD
execution and retain their existing compatible display text at this v1 edge.
They must not be flattened earlier, logged as a success, or replaced by an
unreviewed generic response variant.

## Event ownership matrix

All events are daemon-originated immutable view snapshots. Every v1 event is
best-effort, in-memory only, non-persistent, and non-replayable.

| Event | Daemon producer / state owner | Delivery path | Consumer responsibility |
|---|---|---|---|
| `StatusChanged` | daemon lifecycle/status authority | broadcast after `SubscribeEvents` | treat as an advisory status snapshot |
| `SymbolViewUpdated` | quote cache and feed-lease authority | broadcast | apply freshness/generation checks |
| `OrderBookViewUpdated` | order-book cache and feed-lease authority | broadcast | tolerate missed/reordered updates |
| `TickerViewUpdated` | ticker cache and feed-lease authority | broadcast | tolerate missed/reordered updates |
| `CandlesViewUpdated` | candle cache and feed-lease authority | broadcast | tolerate missed/reordered updates |
| `KlineUpdated` | normalized K1m cache and subscriber interest authority | bounded subscriber-scoped session queue | tolerate drops under backpressure and refresh authoritatively |
| `TimelineViewUpdated` | timeline cache and feed-lease authority | broadcast | tolerate missed/reordered updates |
| `Heartbeat` | daemon event publisher | broadcast | liveness hint only; no replay assumption |

The session owns the bounded outbound queue (256), forwarder tasks, lag
logging, and subscriber cleanup. It may drop scoped events under backpressure;
the daemon remains the sole state and subscription authority. The TUI must use
its existing refresh/reconnect and freshness/generation logic rather than
assuming reliable event delivery or global ordering.

## Boundary leakage audit

### Confirmed containment

- `message.rs` contains serde data declarations only. It imports no OpenD
  protobuf type, protocol ID, codec/frame/session/runtime type, terminal
  widget, terminal color, renderer row, cache, retry loop, or I/O primitive.
- The TUI imports IPC contracts and shared domain/view data but no `opend`,
  `proto`, or transport module. Its normal IPC paths use the Unix socket
  facade; rendering modules do not issue IPC.
- Handlers call `DaemonService` only. They do not access `OpendRequester`,
  protobuf messages, or raw protocol IDs.
- Shared `Security`, market/feed, watchlist, and immutable view DTOs are
  domain values rather than duplicated TUI structs. `KlineCandleView` is the
  one IPC-local event/history view DTO and is owned by `message.rs`.

### Deliberately contained risks

| Risk | Evidence | Current disposition |
|---|---|---|
| Daemon/contract SCC | `IpcResponse::Status` uses `DaemonStatus`; daemon fanout publishes `IpcEvent` | Registered two-node SCC only. Do not move types during this audit. Wave-6 coordinated migration is required. |
| Daemon implementation result in a response | `RefreshWatchlistAck.result` names `daemon::service::RefreshWatchlistResult` | Existing v1 public/serialized compatibility surface. Treat as SCC/public-type evidence for a later coordinated lower-view migration, not as justification for an opportunistic DTO change. |
| Historical error fragmentation | operation-specific string-bearing v1 error responses | Preserve response variant and message text. Typed failure distinctions stay internal until a versioned/approved error-contract design. |
| Repeated outbound response mapping | several handlers call `outbound.send` directly while family adapters use `send_response` | Small adapter-level duplication only. A future helper must preserve awaiting, channel-close error text, response order, and each existing error variant; do not centralize policy. |
| TUI direct use of generic one-shot helpers | TUI IPC workflow modules call `client::send_recv` / `send_recv_typed` | This is an IPC client facade, not direct OpenD usage. It is a candidate for a narrow TUI IPC connection boundary, with typed transport behavior preserved. |
| TUI request construction and response matching distributed by feature | `ipc.rs`, `ipc_live.rs`, membership, reorder, stock-detail, activation, mutation modules | Feature-local response validation prevents a single UI-specific transport DTO. Consolidation requires a call-site and request-correlation inventory first. |

## Contract stability review

Protocol v1 is a coordinated daemon/TUI release, with no on-wire negotiation.
The current compatibility evidence is:

1. `tests/fixtures/ipc/get_status_v1.json` and
   `tests/fixtures/ipc/heartbeat_event_v1.json` decode and re-encode exactly.
2. `tests/ipc_contract_governance_tests.rs` verifies variant registry
   completeness, data-only DTO restrictions, forbidden protocol/terminal
   imports, envelope round trips, representative encoded-size budgets, event
   queue/backpressure declarations, and duplicate DTO names.
3. `tests/ipc_tests.rs` covers frame, codec, DTO serialization, status, view,
   mutation, K-line, and event shapes.
4. `tests/architecture_dependency_governance_tests.rs` confines the one
   registered SCC and prevents daemon imports of IPC runtime modules.

No version field, handshake, default, enum name, field name, response mapping,
fixture, frame maximum, or encoded-size budget changed in this audit.

## Safe future sequence

1. **Evidence-freeze only (next IPC contract step):** expand representative
   immutable v1 status/event fixtures and record byte sizes plus public Rust
   type identity. Do not move DTOs.
2. **TUI IPC facade design (separate high-risk candidate):** inventory all
   one-shot and live call sites; introduce a private bounded connection/framing
   mechanism below feature operation facades only after timeout, frame,
   request-correlation, typed transport error, reconnect, and lifecycle tests
   are frozen. Do not move OpenD transport into TUI workflows.
3. **Lower contract-view introduction (separate coordinated SCC phase):** add
   narrowly named data-only status/event views below daemon and IPC, with pure
   conversions and exact v1 JSON/size evidence. Keep mutable state, policy,
   cache, and runtime out of that module.
4. **Envelope/event-bridge migration:** switch envelope fields and daemon event
   publication through an IPC runtime bridge only in a matched daemon/TUI
   release. Remove both registered SCC edges only after graph closure proves
   zero SCCs.
5. **Historical error modernization:** only after negotiation/version design,
   introduce a typed wire error category. Never consolidate legacy
   message-only errors as incidental cleanup.

Each step is independently reversible. The registered Wave-5 TUI IPC and
Wave-6 SCC candidates remain the governing implementation plans; this audit
adds no implementation authorization.

## Audit verification ownership

| Concern | Primary regression owner |
|---|---|
| Variant inventory, fixtures, codec, sizes, data-only DTOs, event semantics | `ipc_contract_governance_tests` |
| DTO/frame serialization and response shapes | `ipc_tests`, `frame_codec_tests` |
| Exhaustive request routing | `ipc_handlers_modularization_tests` |
| Daemon service behavior and IPC adapter outcomes | `daemon_tests`, `phase329_watchlist_runtime_tests` |
| TUI flow/lifecycle and no protocol dependency | `tui_live_lifecycle_tests`, daemon/TUI and architecture boundary tests |
| SCC containment and layer direction | `architecture_dependency_governance_tests` |

## Rollback

This Phase-047 audit changes only documentation and an audit-coverage guard.
Rollback is removal of `docs/ipc_boundary_ownership.md` and its documentation
assertion. It does not require a daemon/TUI coordinated binary rollback because
it does not alter the contract or runtime.
