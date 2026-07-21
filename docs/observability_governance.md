# Observability Governance

## Purpose

Runtime state, latency, failures, and lifecycle transitions must be diagnosable without moving business authority into logging, metrics, IPC DTOs, domain models, or renderers.

The executable inventory is `docs/observability_registry.toml`.

## Ownership model

- **Daemon** owns infrastructure diagnostics for OpenD, subscriptions, leases, caches, IPC sessions, persistence, startup/bootstrap, and shutdown.
- **IPC client/session** owns transport-stage and request-correlation diagnostics at the local boundary.
- **TUI App/workers** own local lifecycle, live-session health, startup timing, and user-visible status candidates.
- **Renderer** owns no business logging or metrics. It reads immutable status/model state.
- **Domain model** owns no logging dependency or diagnostic side effect.
- **IPC contract DTOs** own no diagnostics, sinks, logging, timing, or counters.

Observability is a reader of state and events, never a second writer of business state.

## Runtime metric registry

All metrics in `src/performance.rs` must be registered with:

- unique name;
- owner;
- type/unit;
- producer source;
- lifetime;
- boundedness;
- required diagnostic context.

Current metrics:

- `StartupFirstFrame`
- `StartupDataReady`
- `FirstLiveQuote`
- `FrameRender`
- `IpcRoundTrip`
- `OpendConnect`

The registry stores bounded aggregates (`samples`, `total`, `maximum`, `last`) rather than unbounded observations. A new metric must be added to the registry and completeness tests before merge.

## Structured logging

Production logs use `tracing` in infrastructure/application layers.

Required fields depend on the workflow:

| Workflow | Required context when available |
|---|---|
| Daemon startup/bootstrap | `generation`, `bootstrap_step`, `attempt`, `state`, `duration_ms` |
| OpenD connection | `attempt`, `generation`, bounded `error`, retry delay |
| IPC request | `request_id`, request name, relevant symbol/group/market |
| IPC session | `subscriber_id`, lifecycle event, backpressure/lag count |
| Feed/subscription | semantic owner or subscriber, security, feed/period, outcome |
| Cache/request timeline | protocol/group/key, cache result, connection ID, request sequence |
| TUI async result | session/request/page/group/symbol generation and stale disposition |
| Error/recovery | error class, retryability, state before/after, recovery action |

Rules:

1. Message text describes the event; stable queryable data belongs in fields.
2. Do not log credentials, account secrets, raw tokens, or unrestricted payload bodies.
3. Errors exposed to logs/files must be bounded where upstream text is unbounded.
4. INFO records meaningful lifecycle/operation outcomes, not per-frame/per-idle-loop spam.
5. DEBUG may record high-frequency state details; TRACE requires explicit need.
6. WARN/ERROR represent actionable degradation/failure and include recovery context.
7. Diagnostic statements must correspond to actual attempted/sent/completed operations.

## Error classification

`MooError::class()` provides stable internal classification:

- `Configuration`
- `Connection`
- `Timeout`
- `Protocol`
- `Persistence`
- `Validation`
- `RateLimit`
- `Capability` — a local client implementation does not support an optional operation;
- `OpenDRejection` — OpenD decoded a request and returned a non-success `retType`;
- `Internal`

`MooError::is_retryable()` is true only for connection, timeout, and rate-limit classes. Capability and OpenD rejection failures are not retried blindly: callers must change capability/request conditions or use an explicitly approved recovery path.

Classification rules:

- classification is based on typed variants, never string parsing;
- adding a `MooError` variant requires adding an exhaustive class mapping and tests;
- retryability is consumer-facing recovery semantics and must not change silently;
- IPC transport errors retain stage and `io::ErrorKind`; connection-loss classification remains typed;
- a recoverable external error must not panic or become success-empty.

## Diagnostic context propagation

Identity must follow work across asynchronous boundaries:

- request ID across IPC request/response;
- subscriber ID across session-owned interests and cleanup;
- OpenD connection generation across supervisor/bootstrap/status;
- TUI session/request/page/group/symbol generation across worker result application;
- protocol/group/connection/request sequence across request timeline entries;
- benchmark security/generation/batch/request ID across RS diagnostic events.

Logs do not replace fencing. The same identity used for correctness should be available for diagnostics where safe.

## Startup diagnostics

Daemon startup and generation bootstrap record named stages, attempts, generation, state, duration, and errors. Shutdown records start, task/resource cleanup, persistence, socket cleanup, and completion.

TUI startup records:

- first-frame latency separately from network/data readiness;
- startup generation;
- elapsed time;
- wait kind;
- retry attempt and bounded delay.

Startup diagnostics must not block first render or alter startup decisions.

## IPC diagnostics

- Request handlers log request ID and operation-specific identity.
- Sessions log subscriber connect/disconnect and cleanup.
- Backpressure and lag are explicit WARN outcomes.
- Transport errors preserve connect/write/read/encode/decode/response-validation stage.
- IPC DTOs contain no logging calls or diagnostic side effects.
- Payload logging is forbidden by default; log bounded identities/counts instead.

## OpenD connection diagnostics

The daemon supervisor owns OpenD connection observability:

- attempt and generation;
- connecting/ready/backoff/disconnected/shutdown state;
- bounded error text;
- retry timing;
- bootstrap per generation;
- connection-lost and cleanup transitions.

`OpendConnect` measures TCP connection completion separately from InitConnect/bootstrap. Protocol and transport errors remain distinguishable.

## TUI user status versus infrastructure diagnostics

The TUI may display concise user state such as reconnecting, stalled, stale, loading, or mutation failure. It must not become the authority for daemon infrastructure diagnostics.

Detailed diagnostics remain in daemon status/logs or opt-in bounded diagnostic sinks. User-visible status arbitration is presentation state and does not rewrite business or infrastructure state.

## Diagnostic sinks

Every sink declares owner, enablement, format, bounds, and disposal:

- tracing: process lifetime and configured filtering;
- request timeline: structured JSON through tracing target;
- benchmark JSONL: opt-in path, structured events, diagnostic owner;
- industry detail diagnostic: opt-in, 1 MiB file cap and 1024-character line cap;
- startup timing: opt-in stderr, bounded one-line events;
- in-memory diagnostics: bounded counters/maps/snapshots with owner lifetime.

A new file sink requires retention/size policy, safe path/config, no credentials, flush/error policy, and tests.

## Boundary prohibitions

Automatic review failure:

- `tracing`, `log`, `println!`, or `eprintln!` in domain type modules;
- business logging in renderer modules;
- logging/timing/counter side effects in `src/ipc/message.rs`;
- metrics without a registered owner;
- errors classified by message substring;
- operation-completed diagnostics emitted before completion;
- unbounded per-event samples or diagnostic files;
- TUI direct logging of daemon secrets or raw OpenD payloads.

## Evolution policy

An observability change must classify:

- metric added/removed/renamed/unit or semantic change;
- log field/event name/level change;
- error class or retryability change;
- diagnostic sink/schema/bound change;
- context identity added/removed;
- user-visible status impact.

Metrics and diagnostic schemas are operational contracts. Renaming or changing meaning requires migration notes and downstream consumer review even when product behavior is unchanged.

## Required phase report

Every phase affecting metrics, logs, errors, diagnostics, startup, IPC, OpenD, tasks, locks, channels, caches, or lifecycle must include `Observability Impact`:

- metrics added/changed/removed and owner;
- structured log events/fields/levels changed;
- error class/retryability impact;
- context propagation impact;
- diagnostic sink/schema/bounds impact;
- startup/IPC/OpenD lifecycle visibility impact;
- renderer/domain/DTO boundary impact;
- focused and full test results.
