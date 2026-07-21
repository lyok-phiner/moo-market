# TUI IPC Access Boundary Audit and Design

## Scope and decision

Phase-048 inventories the TUI's current IPC access paths and designs a future
facade boundary. It changes no request, response, event, JSON, frame, timeout,
reconnect, diagnostic, daemon, or TUI runtime behavior.

The current `TuiIpcClient` is already a useful **feature-operation facade** for
synchronous reads and a launcher for the live session. It is not yet a complete
transport boundary because several feature workers intentionally use the typed
one-shot helper to retain feature-specific timeout, correlation, and response
validation behavior. `ipc_live.rs` is a separate persistent-session adapter,
not an implementation detail that can be merged into a generic one-shot
client.

The IPC v1 wire contract and server-side ownership are documented in
`docs/ipc_boundary_ownership.md`; this document covers only the TUI side of
that boundary. No ETF functionality is added, restored, or expanded.

## Current layers and owners

```text
App / feature workflow and presentation state
        |
        +-- feature-operation facade: TuiIpcClient and feature-local adapters
        |       |
        |       +-- one-shot IPC runtime: client::send_recv / send_recv_typed
        |
        +-- persistent live-session adapter: tui::ipc_live
                |
                +-- IPC codec, framed Unix stream, event/read lifecycle
                        |
                        +-- daemon IPC v1 contract
```

| Layer | Current owner | Owns | Does not own |
|---|---|---|---|
| App/feature workflow | TUI application maintainers | UI state, selection, refresh cadence, request generation, stale-result acceptance, optimistic UI, presentation status | daemon state, OpenD connection, codec/frame implementation |
| Feature-operation facade | TUI application maintainers | request construction, operation-specific expected response/error variants, UI result shapes | OpenD protocol mapping, daemon policy |
| One-shot runtime | client API / IPC runtime owners | Unix connect, frame read/write, JSON codec, typed transport stages and I/O kinds | UI timeout/retry policy, selection/generation/fence semantics |
| Live-session adapter | TUI application maintainers | subscription handshake, per-connection ensure sequence, reconnect loop, live response/event dispatch, stop/join lifecycle | daemon subscription authority and mutable daemon caches |
| IPC contract | IPC contract maintainers | v1 DTO serialization | UI workflow/state or transport lifetime |
| Daemon | daemon service maintainers | requests, subscriptions, cache, remote operations, events | TUI state and terminal behavior |

The current `client::send_recv` and `client::send_recv_typed` names are
historical shared one-shot IPC helpers. Despite their module location, their
implementation talks only to the daemon Unix socket and does not create an
OpenD client, use OpenD protobufs, or bypass daemon authority.

## Feature usage inventory

| Feature | Current IPC usage | Classification | Current owner | Proposed owner/boundary |
|---|---|---|---|---|
| Startup / reload | `TuiIpcClient::load_watchlist_membership`, rank, breadth, industry calls; startup worker publishes results | business queries plus worker lifecycle | `startup.rs`, `ipc.rs` | Keep feature composition in startup; retain typed operation methods in `TuiIpcClient` |
| Watchlist dashboard / group list | status, watchlist view or selected-group membership, group list; optional group-list failure is non-fatal | business query and response composition | `ipc.rs`, `ipc_group_membership.rs` | A watchlist feature facade may own request/response mapping; App owns selected group and reload effects |
| Group activation | `GetWatchlistSecurities` or `GetWatchlistView`, worker timeout, request id equal to activation generation, response conversion | lifecycle/refresh operation; correlation and response validation | `group_activation.rs` | Keep generation, timeout, response validation, and stale-result gate with group-activation feature; delegate only typed round-trip mechanism later |
| Configured membership refresh | configured-group then configured-members request, worker timeout, exact request-id/group validation | refresh/retry operation; correlation and response validation | `membership_refresh.rs` | Keep two-step sequencing, timeout, ID/group validation, membership publication acceptance in membership feature |
| Watchlist mutation | `ModifyConfiguredWatchlist`, allocated ID/mutation/fence fields, timeout and typed transport classification, exact response fence/symbol/op validation | business mutation plus transport failure classification | `watchlist_mutation.rs` | Keep request allocator, fence validation, optimistic-state reconciliation, and typed error-to-outcome mapping feature-local |
| Watchlist reorder | `MoveWatchlistItem` via `TuiIpcClient`, background worker and App stale/fence acceptance | business mutation plus worker lifecycle | `ipc_reorder.rs`, `reorder_worker.rs`, `app_reorder.rs` | Keep reorder command identity and App reconciliation; later facade method may own variant mapping while runtime owns only exchange mechanics |
| Stock detail | `GetSnapshot`, canonical-security result check; App generation and daemon-connection-generation acceptance | business read plus stale-result protection | `ipc_stock_detail.rs`, `app_stock_detail.rs` | Keep canonical identity validation with stock-detail operation; App keeps generation/state acceptance |
| Detail secondary feeds | order book, ticker, timeline reads with individually independent results | business reads | `ipc.rs` | Keep public operation result shape; a later detail facade can own operation-specific variant mapping |
| Cached core quote | `GetSymbolView` | business read | `ipc.rs` and App refresh caller | Keep facade operation; App decides when to refresh/apply |
| Period rank | `GetUsFiveMinuteGainers`; App owns five-second refresh guard/cadence and stale panel state | refresh operation | `ipc.rs`, `app_rank.rs` | Keep cadence/stale state in rank feature; facade owns request/response mapping only |
| Market breadth | `GetMarketBreadth`; workflow owns five-second cadence, in-flight guard, stale threshold | refresh operation | `ipc.rs`, `market_breadth.rs` | Keep cadence/error/stale policy in breadth workflow; facade owns operation mapping only |
| US industry panel | facade method is currently a deliberately deprecated error-returning compatibility stub; App owns refresh state | compatibility residue, not a transport path to extract | `ipc.rs`, `app_us_industry.rs` | Leave unchanged in this phase; inventory consumer/removal criterion separately rather than hiding it in a transport extraction |
| Live watchlist / relative strength | raw framed persistent Unix session: `SubscribeEvents`, per-symbol `EnsureSymbolFeeds`, optional `EnsureRelativeStrengthK1m`, event/read loop | session lifecycle, reconnect, event lifecycle, diagnostics | `ipc_live.rs`, called by `app_live.rs` | Retain as a separate live-session adapter; App keeps session generation, freshness/data-integrity acceptance, recovery decision, and state application |

## What feature code knows today

### Necessary feature knowledge — retain

The following are UI semantics, not generic transport details, and must not be
hidden by a facade:

- **Request correlation:** group activation uses its generation as request ID;
  membership, mutation, and reorder use a monotonic allocator; stock detail
  uses a stable operation ID but gates completion with App request and daemon
  connection generations.
- **Stale-result policy:** App accepts group, membership, reorder, detail, and
  live results only when their current generation, group/security identity, or
  daemon connection generation still matches.
- **Mutation fences:** watchlist mutation validates request ID, group,
  operation, single requested security, confirmed order, and daemon-provided
  fence before an optimistic state is retained.
- **Refresh/retry policy:** rank and breadth own cadence/in-flight/stale policy;
  startup owns retry/backoff; membership and group activation own their worker
  scheduling and timeout behavior.
- **Live-state policy:** App owns live-session generation, data-integrity and
  freshness decisions, membership re-sync on connect, stall detection, and
  restart decision.
- **Feature response semantics:** a selected group response is converted into
  the existing `WatchlistView`; a stock snapshot must contain the canonical
  requested `Security`; the group-list load is intentionally best-effort for
  the surrounding membership result.

### Transport detail — candidate to centralize only behind a narrow runtime

These mechanics are currently repeated or directly visible in feature worker
modules:

- create or enter the shared Tokio runtime;
- execute a one-shot Unix socket exchange;
- codec encode/decode and length-prefixed frame read/write;
- preserve `IpcTransportError` stage and `io::ErrorKind`;
- apply a caller-supplied timeout around a one-shot exchange;
- reject an envelope that is not an `IpcMessage::Response`.

A future runtime boundary may centralize these mechanics. It must expose the
same typed result and must **not** choose a request ID, interpret an
operation-specific response, convert a remote `WatchlistError`, decide a
retry, or discard stale UI work.

### Persistent-session detail — do not conflate with one-shot runtime

`ipc_live.rs` necessarily knows framing and `UnixStream` because one connection
carries a handshake, initial ensures, optional K-line history, and an ongoing
interleaving of events and responses. It also owns:

1. connect;
2. `SubscribeEvents` request and acknowledgement;
3. ordered per-visible-symbol BasicQuote ensures and initial views;
4. optional relative-strength ensure/history exchange;
5. `Connected` publication;
6. event/response forwarding while live;
7. reconnect notification, 250ms wait, and full re-establishment; and
8. cancellation and thread join when `TuiLiveUpdates` is dropped.

A one-shot helper cannot replace this lifecycle. The App must continue to own
which session generation is current and whether a received update changes UI
state.

## Error, timeout, and reconnect ownership

| Concern | Owner now and after a future extraction | Invariant |
|---|---|---|
| Codec/frame/connect/read/write stages | one-shot runtime / live-session adapter | preserve `IpcTransportError` typed stage/kind for typed path; no string parsing to classify transport failures |
| One-shot request timeout | individual feature worker | timeout wording, deadline, and outcome remain feature behavior; runtime must not add hidden retries |
| Response variant and identity validation | feature-operation facade | validate only the operation's existing v1 success/error variants and expected identity/fence fields |
| Remote application error | feature-operation facade | preserve daemon-provided v1 error message and map to that feature's existing result/outcome |
| Reconnect loop | live-session adapter | no new event stream, no daemon supervisor, reconnect re-establishes the same handshake/ensures |
| Retry cadence/backoff | App feature workflow | retain rank/breadth cadence, startup backoff, membership retry, and stall-recovery behavior |
| Freshness/generation/stale acceptance | App state owner | no runtime helper may mutate App state or accept/discard a response on the App's behalf |

## Target design for a later implementation phase

```text
Feature UI / App state owner
        |
        v
Feature IPC facade
  - constructs v1 request with feature-owned correlation fields
  - validates feature-owned response identity/variant
  - returns feature result or typed/local outcome
        |
        v
TUI IPC client runtime
  - one-shot typed exchange OR a separately explicit live-session primitive
  - socket, codec, frame, typed transport stage
  - no request IDs, no retries, no UI state, no daemon policy
        |
        v
IPC v1 contract and daemon
```

### Proposed named boundaries

1. **`tui/ipc_connection.rs` (candidate, private):** a small one-shot typed
   exchange mechanism. It accepts a fully constructed `IpcRequest` and returns
   `IpcResponse` or `IpcTransportError`. It may receive a timeout from its
   caller only if that preserves the caller's timeout wording and behavior.
   It must not own a Tokio runtime policy beyond the existing shared runtime.
2. **Existing feature facades:** retain or create private feature-local
   operations for membership/group activation, watchlist mutation/reorder,
   stock detail, dashboard reads, rank, and breadth. They own response mapping
   and all feature correlation semantics.
3. **`tui/ipc_live.rs` (retain initially):** remains a dedicated persistent
   live-session adapter. A later extraction may isolate a *protocol-neutral*
   session state/transition model only after reconnect, event ordering,
   initial-ensure, diagnostic, and cancellation behavior is fully frozen.
4. **`TuiIpcClient` (stable outer facade):** remains the public TUI operation
   entry point. Public method paths and return/error text must stay stable in a
   behavior-preserving extraction.

The target deliberately does not introduce a generic `common`, `shared`, or
`utils` module, does not make renderers perform IPC, and does not move OpenD
transport into the TUI.

## Candidate decision

| Candidate | Decision | Reason and prerequisite |
|---|---|---|
| Document feature/runtimes ownership | **safe now — completed by this audit** | Documentation only; no runtime effect. |
| Private one-shot `ipc_connection` extraction | **requires migration** | Freeze all direct TUI call sites, typed/untyped error text, timeout behavior, runtime-entry behavior, request correlation, and response-order tests first. Avoid simply wrapping `send_recv` without reducing a proven responsibility boundary. |
| Feature-local response facades | **requires migration** | Extract only one feature family at a time with its existing tests; preserve all exact response/fence/security validation. |
| Live-session state-transition extraction | **requires migration / high risk** | Must preserve handshake, ensure order, event forwarding, reconnect delay, diagnostics, cancellation, and session-generation interaction. |
| Move App generation/freshness/retry policy to transport | **should remain unchanged** | These policies define UI correctness and state authority. |
| Consolidate request IDs into one global transport allocator | **should remain unchanged** | IDs have feature-specific correlation meaning; a central allocator would obscure ownership and can alter fences/stale gates. |
| Move response validation to daemon or IPC DTOs | **should remain unchanged** | It would blur feature expectations with daemon authority or wire declarations. |
| Add retries, pooling, a second event stream, protocol negotiation, or direct OpenD access | **out of scope / should remain unchanged** | Not justified by this audit and violates existing boundary constraints. |

## Required migration evidence

Before implementing the one-shot candidate, add or freeze focused evidence for:

- one-shot connection, encode, write, read, decode, unexpected-envelope, and
  disconnect typed classifications;
- per-feature timeout wording/deadline and no implicit retry;
- exact request IDs, request payloads, response variants, and all identity /
  fence checks for group activation, membership, mutation, reorder, and stock
  detail;
- App stale-result gates and optimistic-order rollback/reconciliation;
- live connection handshake, per-connection ensure order, K-line request
  behavior, reconnect delay, stop/join cleanup, event delivery, and App
  session-generation/freshness behavior;
- no `opend`, `proto`, transport, daemon internal, renderer, or new IPC
  contract dependency in an inappropriate TUI layer;
- `ipc_tests`, `tui_live_lifecycle_tests`, TUI architecture/boundary tests,
  watchlist mutation tests, full regression, and clippy.

The current focused evidence already includes typed mutation transport
classification, live session reconnect and re-ensure behavior, deterministic
live request builders/payload identity, and TUI/daemon boundary guards. It is
sufficient for this design audit, not authorization for the extraction.

## Phase-049 narrow migration

Phase-049 implements the first reversible one-shot migration using **group
activation only**. `src/tui/ipc_connection.rs` is private to `tui` and owns the
selected path's Unix connect, request-envelope codec, framed write/read,
response-envelope check, and existing `IpcTransportError` stage/kind mapping.
`group_activation.rs` now calls `TuiIpcConnection::exchange` inside its
existing caller-owned timeout.

The boundary is deliberately narrow:

- group activation still creates `GetWatchlistSecurities` or
  `GetWatchlistView`, assigns `pending.generation` as the request ID, chooses
  its timeout and its unchanged timeout string, validates/converts the response,
  and emits its feature result;
- `App` still owns activation coalescing, current-generation acceptance, group
  selection, state changes, and stale completion rejection;
- no other one-shot path and no persistent live session moved;
- `ipc_connection.rs` does not allocate IDs, retry, interpret a response
  variant, apply a feature error, or mutate App state.

Focused unit coverage proves byte-equivalent selected request construction,
response return, and typed connect-stage error preservation. The group
activation lifecycle tests continue to prove generation coalescing/fencing.

## Phase-050 read-only expansion

Phase-050 migrates the configured-membership refresh worker's two sequential,
read-only exchanges to the same private connection layer:

1. `GetConfiguredWatchlistGroup`; then, only for a matching configured group,
2. `GetConfiguredWatchlistSecurities`.

The membership worker still owns the request construction and shared request
ID, its one-second/caller-provided timeout and unchanged `"membership refresh
timed out"` text, required group/request-ID checks, membership response
validation/projection, and worker result publication. The App still owns
membership freshness, daemon/membership generation acceptance, reload/live
restart, and UI state transitions. `ipc_connection.rs` remains unchanged and
still owns no timeout, sequencing, response semantics, retry, or App policy.

Focused coverage uses a Unix listener to prove that the exact two v1 request
payloads retain `request_id: Some(71)`, occur in group-before-members order,
and return the same ordered membership result. No mutation or live-session
path moved.

## Compatibility and rollback

This audit does not change IPC v1 serialization, request IDs, frame limits,
error strings, timeout values, reconnect delay, event order, generation/fence
logic, diagnostics, or public TUI operation methods.

A future one-shot extraction rolls back as one private TUI-only change by
restoring the direct helper calls in the affected feature facade while retaining
unchanged request/response DTOs and tests. A future live-session extraction
must be rolled back as a separate change; it must never be bundled with a
one-shot transport extraction or daemon/IPC-contract migration.
