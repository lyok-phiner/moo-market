# IPC Contract Governance

## Purpose

The daemon/TUI IPC contract must remain typed, minimal, data-only, bounded, versioned, and reviewable. The executable contract registry is `docs/ipc_contract_registry.toml`; its names must exactly match `src/ipc/message.rs`.

## Current wire contract

| Property | Contract |
|---|---|
| Transport | Local Unix stream socket |
| Frame | Four-byte big-endian `u32` body length followed by JSON bytes |
| Maximum frame | 16 MiB (`DEFAULT_MAX_FRAME_LEN`) |
| Envelope | Serde externally tagged `Request`, `Response`, or `Event` |
| Protocol version | 1 |
| Minimum compatible version | 1 |
| Release model | Coordinated daemon/TUI release |
| Negotiation | Not yet on-wire; independent-release compatibility is not claimed |

Version 1 is a governance baseline, not a claim that older independently deployed binaries negotiate successfully. Until a handshake/capability exchange is added, daemon and TUI remain a coordinated-release pair.

## Ownership

- **Request owner:** IPC client/TUI. A request expresses query or mutation intent; it does not own daemon state.
- **Response owner:** daemon request handler. Every request has one terminal response or a documented response-plus-event relationship.
- **Event owner:** daemon event publisher. Clients consume events as immutable snapshots and apply freshness/generation checks.
- **Session owner:** accepted daemon IPC session task. It owns outbound queue, event forwarder, subscriber cleanup, and connection lifetime.
- **DTO owner:** `src/ipc/message.rs`. DTOs contain serialized data only and own no I/O, cache, retry, rendering, or business calculation.

## Contract registry

`docs/ipc_contract_registry.toml` records:

- protocol and minimum compatible version;
- encoding, envelope, frame maximum, and regression budgets;
- every request, response, and event variant;
- request owner and query/mutation classification;
- request/event relationship;
- response success/error/legacy-push classification;
- event delivery, persistence, and replay semantics.

Adding, removing, or renaming a variant without updating the registry fails governance.

## Versioning policy

Every IPC change is classified before implementation:

| Classification | Allowed change | Required evidence |
|---|---|---|
| Internal-only | No serialized shape or semantic change | Existing round-trip and boundary tests |
| Wire-compatible additive | Optional field with safe default, or capability that old peers safely ignore | Old fixture -> new decoder, absent-field test, current round-trip |
| Capability-gated | New request/event whose use requires negotiated support | Handshake/capability implementation and old/new matrix |
| Coordinated breaking | Rename/removal/type/meaning/envelope change | Protocol version bump, migration/rollback, fixture updates, coordinated release |

Rules:

1. Never infer compatibility only from successful compilation or serde defaults.
2. Required-field additions are breaking.
3. Optional-field additions require an explicit default and an old fixture.
4. Enum variant additions are capability-gated unless old-peer behavior is proven safe.
5. Removing or changing the meaning of a variant is breaking.
6. Build identity is diagnostic metadata, not protocol version.
7. When negotiation is introduced, it must occur before capability-dependent requests or event subscription.

## Forward and backward compatibility

Current supported matrix:

| Client | Daemon | Result |
|---|---|---|
| v1 | v1 | Supported |
| older fixture shape within v1 | v1 | Supported where an explicit serde default exists and is tested |
| v1 | newer coordinated build | Not claimed without that build's compatibility tests |
| newer client | v1 daemon | Must not be claimed or used before capability negotiation |
| unsupported version | any | Must become an explicit typed incompatibility result when negotiation exists |

Checked-in JSON compatibility fixtures under `tests/fixtures/ipc/` are immutable examples of v1 wire shapes. Updating a fixture to make a changed decoder pass is a contract change and requires review.

## Error contract

The current protocol has historical operation-specific error variants. They remain stable v1 contract surface.

Error rules:

- errors are daemon-owned response data, not logs or panics;
- an error never masquerades as success with empty data;
- error text is bounded, operator-readable, and contains no credentials;
- connection/protocol misuse uses `ConnectionError` only for the existing v1 behavior;
- request-specific errors preserve `request_id` where the current variant supports it;
- new error semantics should use a typed code/category plus bounded message rather than adding another message-only variant;
- consolidating historical errors is a coordinated breaking migration, not opportunistic cleanup.

## Message size governance

Frame safety and product-size regression are separate controls:

- hard frame maximum: 16 MiB;
- representative request budget: 64 KiB;
- representative response budget: 8 MiB;
- representative event budget: 2 MiB.

The budgets are regression guardrails, not permission to allocate to the limit. New large collections must define input limits, workload, and bounded behavior. Increasing a budget requires measured payload evidence and review; exceeding 16 MiB requires a versioned frame redesign.

## Event stream governance

All v1 event variants are daemon-originated, best-effort, in-memory, non-persistent, and non-replayed.

Session behavior:

- events are forwarded only after `SubscribeEvents`, except existing subscriber-scoped K-line events delivered through the session lease;
- the daemon session outbound queue is bounded at 256 messages;
- scoped event backpressure drops with diagnostics;
- broadcast lag logs the skipped count and resumes the same consumer;
- disconnect closes forwarding tasks and releases subscriber resources;
- reconnect creates a new client session and re-establishes desired subscriptions/leases;
- consumers must tolerate duplicate, reordered, or missed best-effort events by using generation/freshness and authoritative refresh paths.

A new event must declare owner, ordering, duplicate behavior, lag recovery, persistence, replay, size budget, and capability/version classification.

## Duplicate DTO governance

- IPC contracts reuse shared domain/view DTOs when their semantics and compatibility match exactly.
- OpenD protobuf types, terminal widgets, colors, renderer rows, and mutable daemon internals are forbidden.
- A new IPC-local struct whose field set duplicates an existing public domain/view type requires explicit justification.
- The same DTO must not be independently re-declared in daemon and TUI modules.
- Presentation formatting remains outside IPC DTOs.

Static duplicate-name and forbidden-type checks are backstops; semantic duplication remains a code-review responsibility.

## Required review for an IPC change

Every phase touching `src/ipc/message.rs`, framing, codec, handlers, or event delivery must report:

- registry variants added/changed/removed;
- compatibility classification;
- protocol/minimum version impact;
- request/response/event owner;
- error-contract impact;
- representative encoded sizes before/after;
- event ordering/backpressure/recovery impact;
- duplicate DTO analysis;
- compatibility fixture changes;
- full test and boundary results.
