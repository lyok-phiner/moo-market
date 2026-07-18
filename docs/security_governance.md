# Security and Data Safety Governance

## Purpose

Moo is a local market-data daemon/TUI, not an account or trading client. Security governance prevents future account, credential, session, personal configuration, private market data, and unrestricted upstream payloads from leaking through logs, IPC, diagnostics, caches, or local files.

The executable inventory is `docs/security_data_registry.toml`.

## Sensitive data classification

| Class | Examples | Allowed locations | Disposal |
|---|---|---|---|
| Restricted credential | password, token, API key, session key, authorization header, cookie, OpenD credential | process-local secret provider only | clear/drop immediately after use; never persist |
| Restricted account | account ID, trade/order identity, personal identity | not supported by current product | must not enter current API/IPC/diagnostics |
| Confidential personal configuration | private group names, configured paths, operator preferences | config owner or private local file | owner lifetime; overwrite/remove on reset |
| Confidential market data | private/permissioned quotes, watchlist membership, subscription intent | daemon cache, approved view DTO, private persistence where registered | bounded cache invalidation or explicit persistence lifecycle |
| Operational metadata | request ID, generation, counts, bounded error class | structured logs/status/registered diagnostics | sink retention policy |
| Public/non-sensitive | build ID, protocol ID, aggregate timing | normal logs/docs | sink retention policy |

Classification follows content, not Rust type. A `String`, error, path, protobuf field, or JSON value can be restricted.

## Sensitive data lifecycle

Every restricted/confidential datum requires:

- named owner and purpose;
- allowed in-memory and persisted locations;
- IPC eligibility;
- diagnostic/log eligibility;
- bounded lifetime or explicit cleanup;
- tests when a new location is introduced.

Restricted credentials are never eligible for ordinary logs, IPC DTOs, diagnostic dumps, fixtures, persisted subscription state, or TUI preferences.

## Credential protection

- Current application config intentionally defines no credential field.
- Environment variables and TOML must not add password/token/secret/API-key/session/account fields without a dedicated secret-provider design and threat review.
- Do not print the environment, config source, complete config objects, command lines, or unrestricted upstream errors.
- Secret values must not implement or derive diagnostic output that can be emitted accidentally.
- Secret transport, if introduced, must use a dedicated non-serializable wrapper, shortest practical lifetime, and explicit zeroization/deletion policy.
- Tests and fixtures use unmistakably fake sentinel values and never real credentials.

## Log and diagnostic safety

Production logging follows `docs/observability_governance.md` plus these stricter rules:

1. Never log credentials, account/order/trade data, authorization material, cookies, or unrestricted request/response bodies.
2. Prefer typed identifiers, counts, status, class, retryability, and protocol stage over payload text.
3. External error text sent to logs or diagnostics is bounded and passed through `security::safe_diagnostic_error` or `redact_sensitive_text` when it can contain remote/user input.
4. JSONL and text diagnostic sinks are private local files, opt-in, bounded, and registered.
5. Diagnostic files may contain approved symbol/group operational identity but never account or credential material.
6. Debug/trace level does not relax data classification.
7. Panic/debug dumps and core dumps are not approved secret sinks.

Known sensitive labels include `password`, `passwd`, `secret`, `token`, `api_key`, `apikey`, `authorization`, `cookie`, `session_key`, and `credential`. Detection is a guardrail, not a substitute for semantic review.

## Configuration safety

- Config models use `serde(deny_unknown_fields)` except the deliberately compatibility-only TUI subsection.
- Configuration errors identify the field/path, not the supplied sensitive value.
- Supported environment variables are allowlisted in the config loader.
- Unknown secret-shaped TOML fields fail parsing rather than being silently retained.
- Empty paths, hosts, invalid ports, invalid symbols, invalid log levels, and zero timeouts fail validation.
- Config files are read-only inputs. Moo does not rewrite them or copy their content to diagnostics.
- Paths supplied by environment/config are operator-authorized local paths; writers still apply private file permissions.

## IPC data safety

The Unix-domain IPC boundary is local and coordinated, but is not trusted input.

- Length-prefixed frames are limited to `DEFAULT_MAX_FRAME_LEN` before allocation.
- Malformed/truncated/oversized frames return typed protocol errors without panic.
- JSON decoding must reject non-contract envelope shapes.
- Request parameters are validated by typed domain/service rules and bounded view limits.
- Client-originated response/event envelopes are rejected.
- IPC DTOs must contain no credential/account/order/trade fields.
- IPC error responses must be operator-readable but must not reveal credentials, environment dumps, unrestricted payloads, or internal backtraces.
- Socket files are mode `0600` on Unix after bind.
- No claim of peer authentication or encryption is made. Changing from a private local Unix socket to TCP/network IPC requires a new authentication, confidentiality, replay, and authorization design.

## Cache and persistence safety

- Caches are process-local, owner-scoped, bounded by existing cache policy, and contain no credentials.
- Subscription persistence contains only market security/feed intent.
- TUI preferences contain only UI convenience state and no daemon/OpenD/market payload.
- Persistent JSON and temporary files use private mode `0600` on Unix.
- Persistent writes use same-directory create-new temporary files, flush/sync, atomic rename, cleanup on failure, and final permission enforcement.
- Readers treat missing files as defined by their owner and malformed files as explicit errors/warnings.
- Symlink/path trust remains an operator deployment responsibility; privileged execution is not supported or recommended.

## Diagnostic file safety

Registered diagnostics are opt-in. File sinks must declare:

- owner and environment enablement;
- data class and forbidden content;
- maximum line/file/sample bounds;
- private permission policy;
- cleanup/retention responsibility;
- failure behavior.

Unbounded payload dumps and ad hoc files in request handlers are prohibited. Temporary diagnostics must not become production fixtures.

## File and socket permission policy

On Unix:

- persistent state, preferences, and diagnostic files: `0600`;
- IPC socket: `0600` after bind;
- no world/group-readable default for newly written private files;
- existing target files are re-permissioned after secure replacement/open.

Directory permissions are deployment-owned because paths may be shared application directories. Operators should use private directories (`0700`) for confidential deployments.

Non-Unix platforms receive best-effort filesystem behavior; this phase does not claim equivalent ACL semantics.

## Dependency risk policy

- Dependencies must be sourced from crates.io through `Cargo.lock`; git/path dependencies require explicit review and report justification.
- Production dependencies must use stable releases; wildcard versions are prohibited.
- New dependencies require owner, purpose, feature review, maintenance/advisory review, and least-feature configuration.
- `unsafe` in production code requires a documented safety invariant and focused tests. Existing environment mutation in tests is test-only.
- `cargo audit`/RustSec review is required in release/CI environments where the approved tool and advisory database are available. Offline phase validation must report tool availability honestly and must not silently install tools or require network.
- Lockfile changes trigger full regression and dependency-risk review.

## Prohibited patterns

Automatic review failure:

- credential/account fields in `AppConfig`, IPC request/response/event DTOs, or diagnostics;
- secret-shaped values in committed config/fixture files;
- raw payload logging or formatting complete IPC/OpenD messages into logs;
- unrestricted external error text in file diagnostics;
- state/preferences/diagnostic creation through permissive `fs::write`, `File::create`, or ungoverned `OpenOptions`;
- IPC frame allocation before size validation;
- client-controlled filesystem paths carried over IPC;
- production git dependencies or wildcard dependency versions without approved exception;
- world/group-readable local IPC socket or private files on Unix.

## Evolution policy

A security-relevant change must classify:

- data class added/changed and owner;
- credential/config source and lifetime;
- log/diagnostic exposure;
- IPC validation, size, error, and permission impact;
- cache/persistence/file schema and cleanup impact;
- dependency/unsafe/advisory impact;
- migration and incident rollback plan.

A security hardening change must preserve product semantics unless the phase explicitly approves a compatibility change.

## Required phase report

Every phase touching configuration, environment variables, logs, errors, IPC, OpenD payloads, caches, persistence, files, diagnostics, dependencies, build scripts, or unsafe code must include `Security and Data Safety Impact`:

- sensitive classes and owners affected;
- credentials/secrets introduced or explicitly absent;
- log/error/diagnostic exposure and redaction;
- config validation and environment impact;
- IPC validation/size/error/socket-permission impact;
- cache/file permissions, atomicity, lifetime, cleanup, and migration;
- dependency/unsafe/advisory review;
- focused/full tests and runtime limitations.
