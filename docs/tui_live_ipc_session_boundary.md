# TUI Live IPC Session Boundary Audit

## Scope and decision

Phase-051 audits the persistent TUI live IPC session only. It changes no live
session code, IPC v1 message, daemon behavior, event delivery, reconnect
behavior, TUI state behavior, or OpenD behavior.

**Decision: retain `src/tui/ipc_live.rs` as one cohesive persistent-session
adapter. Do not apply the one-shot `TuiIpcConnection` abstraction to it.**

The private one-shot connection layer deliberately opens one socket, exchanges
one request/response pair, and returns. A live socket instead has a required
multi-step handshake, response/event interleaving, per-connection setup,
continuous reads, reconnect, and cancellation. Reusing the one-shot API would
hide those lifetime semantics or encourage accidental connection-per-message
behavior.

## Session ownership map

| Concern | Current owner | Authority and invariant |
|---|---|---|
| Live session launch and immutable input snapshot | `TuiIpcClient::start_live_watchlist_updates` / `App::restart_live_updates_for_current_model` | App selects visible/core/RS securities, benchmark plan, session generation, and whether relative-strength ensure is skipped. The live adapter receives a snapshot; it does not read App state. |
| Socket and dedicated Tokio runtime lifetime | `ipc_live.rs` | A dedicated thread owns one current-thread Tokio runtime and one Unix stream per connection attempt. It creates no OpenD client and has no daemon state authority. |
| Subscription handshake | `ipc_live.rs` | Send `SubscribeEvents`, require `EventsSubscribed`, then continue. An event or request before the acknowledgement remains a protocol/session error. |
| Per-connection initialization | `ipc_live.rs` | For each visible quote security in existing order: `EnsureSymbolFeeds(BasicQuote)`, then wait for `SymbolFeedsAck`/eligible initial symbol event. Then optionally issue `EnsureRelativeStrengthK1m` and await K-line history while forwarding intervening events. |
| Event and response interleaving | `ipc_live.rs` | It decodes envelopes on the same stream and translates them to `TuiLiveUpdate`; no second event stream exists. Await helpers explicitly forward eligible interleaved events rather than assuming a response-only stream. |
| Reconnect transport loop | `ipc_live.rs` | A completed/error attempt publishes `Reconnecting` unless stopped, waits 250ms in 25ms cancellation-aware slices, then reconnects and repeats the same handshake/initialization. It does not decide App recovery policy. |
| Live update queue and handle shutdown | `TuiLiveUpdates` | Owns the std mpsc receiver, atomic stop flag, and join handle. Drop sets stop and joins; replacement in App drops the old wrapper before storing a new one. |
| Session generation | App owns `live_session_generation`; `TuiLiveUpdates` carries immutable generation | App increments generation before restart, resets data integrity for it, and only drains a wrapper whose generation equals the current App generation. The transport adapter does not choose or mutate generation. |
| Feature freshness, data integrity, and state application | `App::apply_live_update`, `DataIntegrity`, `LiveEventDiagnostics`, relative-strength state | App records initial/live symbol observations, membership-sensitive integrity checks, reconnect UI status, stalls/recovery, quote/model updates, and K-line cache/relative-strength ingestion. The transport adapter does not mutate App state. |
| Daemon event/subscription authority | daemon/session runtime | Daemon owns feed leases, event production, bounded delivery, and cleanup. TUI reconnect only creates a new IPC session; it cannot create an OpenD supervisor or subscription authority. |

## Lifecycle sequence

### Start and initialization

```text
App increments live_session_generation
  -> App resets DataIntegrity for that generation
  -> old TuiLiveUpdates is dropped (stop + join)
  -> App computes immutable visible/core/RS/benchmark input
  -> ipc_live spawns dedicated thread/runtime
  -> Unix connect
  -> SubscribeEvents -> EventsSubscribed
  -> ordered EnsureSymbolFeeds(BasicQuote) per quote security
  -> optional EnsureRelativeStrengthK1m -> KlineHistory
  -> TuiLiveUpdate::Connected
  -> read responses/events until stop or connection failure
```

The order is behaviorally significant. Initial SymbolView updates are delivered
before `Connected`; an RS history response may be preceded by daemon events;
and each reconnect repeats the subscription/ensure sequence rather than
assuming a prior connection's leases or event registration survive.

### Failure and reconnect

```text
read/write/codec/handshake/connection failure or completed attempt
  -> if stop requested: return
  -> TuiLiveUpdate::Reconnecting(message)
  -> cancellation-aware 250ms delay
  -> new Unix connection and complete initialization again
```

The App reacts to `Reconnecting` by marking relative strength reconnecting,
recording diagnostics, and exposing the established UI error. On `Connected`,
it clears live error state, triggers membership reconciliation, refreshes core
quotes, and records recovery status where applicable. These are App policies,
not session-transport decisions.

### Shutdown and replacement

`TuiLiveUpdates::Drop` sets the atomic stop flag and joins the worker thread.
The loop observes stop before reconnect, between per-symbol ensures, and during
the sliced reconnect delay. The ongoing live read has a 250ms timeout, so the
steady-state read loop returns to a stop check within that bound.

Initial handshake/ensure/history reads use the existing unbounded framed-read
helpers. Therefore cancellation responsiveness during an unresponsive initial
handshake is a known design risk; this audit does not change it. Any future
cancellation-bound change must preserve existing request order, user-visible
errors, and reconnect semantics and needs a dedicated timeout/lifecycle design.

## Generation, freshness, and stale delivery

### Session staleness — enforced

- App assigns and increments `live_session_generation` before every restart.
- `TuiLiveUpdates` retains the generation with which it was created.
- `App::drain_live_updates` declines to drain a wrapper whose generation no
  longer matches the current App generation.
- Replacing `live_updates` drops and joins the old worker before the new
  wrapper is installed.

This prevents an obsolete **session wrapper** from being accepted after an App
restart.

### Event freshness — policy is intentionally split

The live adapter preserves arrival order from its one stream and does not
perform domain freshness validation. App-side policy owns what an update means:

- `DataIntegrity::begin_session` resets quote baselines on generation change;
- `DataIntegrity` observes duplicate/gap behavior for membership symbols;
- `LiveEventDiagnostics` observes gaps, reconnects, and non-monotonic quote
  timestamps;
- App applies symbol views to the active model/core/ETF views and applies
  K-line history/update data to relative-strength state;
- relative-strength cache entries retain their own request identity checks for
  history responses.

There is no general per-event timestamp rejection gate in `ipc_live.rs` or
`App::apply_live_update`. That is deliberate current behavior, not a missing
transport check: daemon v1 events are best-effort and no event envelope carries
the App session generation. A future extraction must not silently introduce
new stale-event rejection, reordering, deduplication, or freshness semantics.

## Boundary classification

| Responsibility | Classification | Extraction decision |
|---|---|---|
| Unix connect, split stream, codec/frame read/write | session transport mechanism | Retain with the persistent adapter; it is coupled to one stream's lifetime and interleaving. |
| Subscribe acknowledgement, initial ensure ordering, K-line-history wait | session lifecycle/protocol sequencing | Retain initially; order and event-forwarding are behaviorally coupled. |
| Reconnect attempt, 250ms delay, cancellation flag, worker thread/join | session lifecycle | Retain initially; moving only the loop would still require all setup/read contracts. |
| `TuiLiveUpdate` translation | session adapter boundary | Retain until a transition model has complete order/error tests. It is the current narrow adapter-to-App seam. |
| Session generation and restart input | App/feature policy | Must remain App-owned. |
| App acceptance, UI status, membership refresh, core refresh, stall recovery | App state/feature policy | Must remain App-owned. |
| Quote integrity/freshness observations and RS cache ingestion | App/domain-feature policy | Must remain outside transport/session mechanism. |
| Daemon feed leases/events/subscriber cleanup | daemon authority | Must remain outside TUI. |

## Relationship to one-shot `TuiIpcConnection`

The one-shot layer and live adapter may reuse the same lower IPC frame/codec
utilities, but they must remain distinct TUI mechanisms:

| One-shot `TuiIpcConnection` | Persistent `ipc_live.rs` |
|---|---|
| one request then one terminal response | handshake plus many request/response/event messages |
| typed `IpcTransportError` return | established live string/status update behavior |
| caller owns timeout around one exchange | session owns steady-state read cadence and reconnect delay |
| no thread, join, or stream persistence | dedicated worker thread, stop flag, join, persistent split stream |
| no event handling | event/response interleaving is central |

Do not generalize `TuiIpcConnection::exchange` into a shared live transport
without a separate design. Doing so would be a broad rewrite and risks changing
error text, frame timing, event ordering, cancellation, or reconnect behavior.

## Risks and existing evidence

| Risk | Existing evidence | Required protection |
|---|---|---|
| Subscribe/ensure/K-line order changes | `tui_live_lifecycle_tests` verifies handshake, re-ensure after reconnect, visible-symbol ensure order, RS payload, and skip-ensure behavior | Keep an ordered socket-script test before any extraction. |
| Events interleave while waiting for setup response | `expect_symbol_feeds_ack` and `expect_kline_history` forward/accept events by existing rules | Add scripted interleaving success/error cases before splitting helpers. |
| Reconnect loses desired setup | lifecycle test verifies reconnect repeats subscription and BasicQuote ensure | Preserve immutable session input and whole-attempt replay. |
| Cancellation/join regression | `TuiLiveUpdates` owns stop/join; live tests exercise dropping updates after sessions | Add bounded shutdown tests for handshake and steady read before changing cancellation. |
| Old App session changes current state | App checks wrapper generation; App live tests cover session/freshness effects | Preserve App-owned generation and add obsolete-wrapper testability before moving update application. |
| New timestamp rejection changes displayed quotes | integrity/diagnostic code observes rather than generally rejects timestamp anomalies | Do not add dedupe/reorder/stale filtering as an extraction side effect. |
| Stall recovery changes behavior | `LiveEventDiagnostics` and App own health/recovery transitions | Retain recovery decision in App; test no duplicate recovery session. |
| Daemon ownership leaks into TUI | daemon/TUI boundary governance prevents OpenD/proto/transport/daemon authority imports | Keep live adapter as IPC/TUI-only client. |

## Future migration proposal

No extraction is authorized by this audit. If later justified, use separate,
revertible steps:

1. **Evidence freeze:** add scripted tests for each handshake response/event
   interleaving case, initial-handshake cancellation bound, connection failure,
   malformed envelope, reconnect delay, and old-session App wrapper behavior.
   Record exact current error/update ordering.
2. **Pure transition introduction:** define a private, protocol-neutral live
   *session transition* model only if it can represent `Connected`,
   `Reconnecting`, initial views, K-line history, and errors without owning a
   socket, thread, App state, retry policy, or domain freshness logic.
3. **Adapter migration:** have `ipc_live.rs` map existing I/O outcomes into that
   pure transition model while retaining socket lifetime, request sequencing,
   cancellation, and reconnect loop in the adapter.
4. **App seam migration:** only after equivalent scripted and App lifecycle
   tests, move App's existing update mapping behind a private App-owned
   transition consumer. App remains the generation/freshness/state authority.
5. **Observation window:** retain old diagnostics and rollback path for a
   release window. Do not combine this work with one-shot expansion, daemon
   change, IPC schema change, or SCC migration.

### Required verification for any future implementation

- exact v1 request payload, request-id, and ordering checks for every setup
  message and reconnect attempt;
- response/event interleaving, error, malformed envelope, disconnect, and
  cancellation/join tests;
- App generation, membership reconnect, core refresh, data-integrity,
  diagnostics, stall-recovery, symbol update, and K-line ingestion tests;
- `ipc_tests`, `tui_live_lifecycle_tests`, `tui_live_refresh_tests`,
  `tui_live_soak_tests`, architecture/boundary tests, full regression, and
  clippy;
- matching no-protocol/no-daemon-authority checks; no new event stream;
- explicit local rollback proof.

## Rollback

This audit changes documentation and a documentation-governance guard only.
Rollback is removal of this document and its guard. A future session migration
must roll back independently by restoring the prior `ipc_live.rs` adapter and
App seam together; it must not require a daemon or IPC v1 contract rollback
unless those surfaces were separately changed.
