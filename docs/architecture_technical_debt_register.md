# Architecture Technical Debt Register

## Phase-100 certified baseline audit

Baseline certification confirms this register is current as of the Phase-100
baseline commit. No new debt category or unowned compatibility facade was found.

## Phase-098 final audit

The modularization program now has an acyclic governed dependency graph and no
remaining daemon/IPC SCC. Remaining entries are deliberately retained because
they are state roots, public compatibility surfaces, or lifecycle-sensitive
modules rather than safe mechanical split candidates.

| Priority | Area | Current owner | Debt | Reason retained | Exit evidence |
|---|---|---|---|---|---|
| P1 | `src/tui/app.rs` / `app_live.rs` | TUI application maintainers | Large App state and live lifecycle modules | App field ownership, generation fencing, startup ordering, and public paths | dedicated lifecycle fixture matrix and state-owner review |
| P1 | `src/tui/ipc.rs` / `ipc_live.rs` | TUI application maintainers | IPC operation and live-session facades remain large | timeout, reconnect, correlation, and compatibility behavior are coupled | IPC lifecycle and soak evidence |
| P2 | `src/daemon/service_watchlist_reorder.rs` | daemon service maintainers | Remote reorder transaction remains large | mutation ordering, rollback, and remote verification form one authority | reorder transaction and reconnect regression evidence |
| P2 | `src/daemon/us_industry_monitor.rs` | daemon service maintainers | Monitor policy and lifecycle remain cohesive | scheduling and ranking updates share daemon state | daemon policy and ranking evidence |
| P2 | `src/config/app_config.rs` / `lifecycle_config.rs` | configuration maintainers | Configuration projection modules remain near caps | defaults, environment names, validation, and error semantics are compatibility-sensitive | schema/environment compatibility review |
| P3 | `src/client.rs` | client API maintainers | Public OpenD facade remains broad | raw methods and response normalization are public compatibility surfaces | separate public API migration |
| P3 | `src/ipc/message.rs` | IPC contract maintainers | Response facade remains source-inventory sized | serialized contract and root paths must remain stable | lower response DTO migration only with immutable fixtures |
| P3 | `src/tui/render.rs` | TUI renderer maintainers | Renderer composition remains near cap | layout/widget order and read-only App boundary are cohesive | renderer snapshot/layout evidence |

## Closed debt

- Daemon ↔ IPC SCC: closed in Phase-097; dependency registry reports zero SCCs.
- Root daemon status/event model ownership: moved to `moo-daemon-models`.
- Obsolete compiled `src/daemon/stats.rs` shim: removed in Phase-098; the
  source anchor remains only for legacy path-based governance audits, while
  public daemon re-exports remain available through the lifecycle facade.
- IPC request ownership: moved to `moo-ipc-protocol` in Phase-095.
- Persistence adapter primitives: governed by persistence foundation crates.

## Maintenance rule

No remaining entry may be addressed by arbitrary line splitting or a dumping
module. Any future extraction requires owner, state, compatibility, rollback,
and focused validation evidence, followed by updates to the dependency and
modularity registries.
