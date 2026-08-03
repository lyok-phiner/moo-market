# Workspace Dependency Graph and Fanout Analysis (000S.12)

Generated from `cargo metadata` on the canonical checkout. All measurements are
from `/home/phiner/projects/moo/code` (primary worktree, canonical `target/`).

## Workspace crate graph (internal edges)

```text
moo (root) -> moo-domain, moo-daemon-models, moo-ipc-protocol, moo-ipc-foundation,
              moo-config-foundation, moo-config-persistence, moo-persistence-foundation,
              moo-rate-limit, moo-security, moo-service-contracts, moo-performance
moo-daemon-models -> moo-domain, moo-ipc-protocol, moo-rate-limit, moo-service-contracts
moo-ipc-protocol  -> moo-domain
moo-service-contracts -> moo-domain
moo-config-persistence -> moo-persistence-foundation
moo-ipc-foundation -> tokio
```

There are no workspace-internal cycles. `moo-domain` is the base crate; the root
`moo` crate is the single integration point for every other crate.

## Reverse dependents (workspace)

```text
moo-domain:            moo, moo-daemon-models, moo-ipc-protocol, moo-service-contracts
moo-ipc-protocol:      moo, moo-daemon-models
moo-daemon-models:     moo
moo-rate-limit:        moo, moo-daemon-models
moo-service-contracts: moo, moo-daemon-models
moo-security:          moo
moo-performance:       moo
moo-ipc-foundation:    moo
moo-config-foundation: moo
moo-persistence-foundation: moo, moo-config-persistence
moo-config-persistence: moo
```

Every workspace crate is a dependency of the root `moo` crate, so any edit to
any of them changes the root rlib and relinks the whole root test surface.

## Test binary mapping

- 176 root `moo` test targets (167 `tests/*.rs` + 8 declared `[[test]]` + lib
  unit tests).
- Every integration test links the root `moo` rlib; 178 test binaries are
  relinked whenever the root rlib changes (measured in S11: one touched source
  file -> 475s nextest build).
- Test usage by concern (168 test files): 20 use `moo::tui`, 30 use
  `moo::daemon`, 28 use `moo_domain`.

## Compile timing evidence

| Step | Warm | Cold | Notes |
|---|---|---|---|
| root lib check (clippy) | 1-13s | 167-190s | monolithic crate, check profile |
| root lib build + 178 test links (nextest) | 14s | 475-565s | codegen + link dominated |
| doctests | 2s | 16-23s | 0 doctests today |

Warm root lib build: 13.9s (`cargo build --lib -p moo`).

## High-fanout modules

The root `moo` lib contains 54,106 source lines across 30 top-level module
directories. The single highest-value, most-changed subtree is the TUI:

```text
src/tui             127 files  18,614 lines   (~34% of the root lib)
src/tui_rs_data       4 files     673 lines
src/tui_curve         2 files     317 lines
src/tui_renderer      2 files     264 lines
src/curve             8 files   1,287 lines
src/watchlist_runtime 5 files   1,101 lines
-----------------------------------------------
move set total      148 files  22,256 lines   (~41% of the root lib)
```

## Inbound edges into the TUI move set (must be resolved by an extraction)

```text
src/app/runtime/pipeline.rs   uses crate::tui_rs_data::RSIntradaySnapshot (1 type)
src/audit/dependency_audit.rs include_str! source-text references (governance, not a link)
```

All other consumers of the move set live inside it (tui_curve, tui_renderer,
curve, watchlist_runtime, intraday_series). The single real decoupling needed
for a `moo-tui-core` extraction is moving `RSIntradaySnapshot` (a pure data
type) into a crate both root and the TUI link (e.g. `moo-domain`).

## Outbound edges from the move set (become `moo::` imports)

```text
crate::tui 204, crate::api 42, crate::curve 32, crate::tui_rs_data 24,
crate::timeline_handoff_trace 21, crate::app 15, crate::ipc 14,
crate::performance 10, crate::rs_store 7, crate::watchlist_runtime 4,
crate::security 2, crate::normalizer 2, crate::etf_manifest 2, crate::client 2,
crate::tui_renderer 1, crate::tui_curve 1, crate::daemon 1
```

## 000S.13 outcome (Boundary A implemented)

`moo-tui-core` was extracted: 148 files / 22,256 lines moved from `src/` to
`crates/moo-tui-core/` (the root lib shrank from 54,106 to ~31,850 lines). The
root `moo` crate does not depend on it; the `moo-tui` binary lives in the crate;
the root tests dev-depend on it. `RSIntradaySnapshot` moved to `moo_domain`.

Measured fanout (actual Cargo evidence):

- TUI edit: root lib rlib NOT regenerated (rlib mtime verified); 23 root test
  binaries relink (was 178, -87%); build ~3min for the affected subset.
- Daemon edit: root lib regenerates; ~168 root test binaries relink (Boundary B
  is therefore triggered and staged as the next phase).
- Warm no-op full-fast: ~54s; workspace nextest 2350 tests, 0 failed.

## 000S.14 outcome (Boundary B implemented)

`moo-daemon-core` was extracted: the daemon service (80 files / 13,141 lines),
subscription, daemon IPC (server/session/handlers/product_compat/interest_helpers),
and the `moo-daemon` binary moved into `crates/moo-daemon-core/`. `opend`,
`transport`, `session_cache_*`, and `diagnostics` remained in root (they are
dependencies of the root `moo` diagnostics bin; daemon-core depends on root).
11 daemon test files moved into the crate (240 daemon lib tests + 10 timeline
tests + lifecycle process tests). Measured: a daemon service edit relinks
~12-15 root test binaries (was ~168, -92%; target >=70%) and the root lib rlib
is NOT regenerated. The daemon crate's own recompile (~250s on 4 cores)
dominates the daemon-edit wall time; the root rlib is unchanged.

## 000S.15 outcome (Boundary 1: moo-market-data-service)

The MarketDataService core was extracted: Canonical Product registry, Product
validation cache, Resident Session Cache, replay journal, the Canonical
MinuteBar producer, and the quote/timeline/K1M/membership mirrors moved into
`crates/moo-market-data-service` (pure moo_domain/chrono deps). daemon-core
holds a `moo_market_data_service::MarketDataService` and calls its mirror
methods. Measured: a market-data edit builds the daemon-core tests in ~8s
(was ~300s, -97%). A daemon-core service edit still rebuilds the crate
(~250s); Boundary 2 (subscription-runtime and/or daemon IPC-runtime) is the
staged follow-up.

## 000S.16 outcome (Boundary A: moo-subscription-runtime)

SubscriptionTable, FeedLeaseTable, SubscriberId/Key, lease lifecycle, and the
related tests moved into `crates/moo-subscription-runtime` (moo_domain +
serde deps). Measured: a subscription edit builds the daemon-core tests in
~11s (was ~250-300s). Boundary B (moo-daemon-ipc-runtime: server/session/
handlers via narrow service interfaces over the 31 daemon methods the handlers
use) is the staged follow-up; the interface plan is documented in the S16
report.

## Proposed boundaries (measured expectation)

### Boundary A: `moo-tui-core` (Stage 3)

Move {tui, tui_rs_data, tui_curve, tui_renderer, curve, watchlist_runtime} into
`crates/moo-tui-core` (depends on `moo` root + `moo_domain`; root does NOT
depend on it; the `moo-tui` bin links both). Decouple `RSIntradaySnapshot` to
`moo-domain`.

Expected effect:

- TUI-only edit: root rlib unchanged -> the ~148 non-TUI root test binaries do
  NOT relink. Relink count for a TUI edit drops from ~178 to ~30 (TUI unit
  tests + 20 TUI integration tests + the bin).
- Root lib shrinks by ~41% (54k -> ~32k lines) -> faster check/build for every
  daemon/domain edit.
- Editing `moo-tui-core` compiles only that crate (plus root's unchanged
  rlib).

### Boundary B: `moo-daemon-core` (Stage 6, only if justified)

Move {daemon, opend, ipc, api(daemon-side), config, session_cache_*} out of
root. Root keeps TUI + shared types. Breaks the remaining daemon-edit fanout:
daemon edits no longer touch the TUI crate/tests.

## Migration plan (staged)

1. dependency and compile graph (DONE — this document + S11 measurements)
2. test classification (DONE — 20 TUI / 30 daemon / 28 domain / rest governance+integration)
3. extract `moo-tui-core` (Boundary A) with the `RSIntradaySnapshot` decoupling
4. move TUI unit + integration tests to the crate
5. measure fanout before/after (TUI edit relink count, root lib compile time)
6. extract `moo-daemon-core` (Boundary B) only if measurements justify
7. integrate package-aware focused validation
8. benchmark and authorize full validation

## Prohibited root-crate coupling patterns

- adding new code under `src/tui` that imports daemon internals;
- re-exporting moved crate types through the root `moo` lib (re-export churn
  would relink the 178 binaries again);
- shared utility modules mixing daemon and TUI concerns;
- test support compiled into the production library.
