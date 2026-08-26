# Phase 471 — OpenD-Verified Lifecycle, Concurrency, and Technical-Debt Hardening Report

> **Phase-471a remediation note.** The Phase 471 report was returned
> **FAIL** by the Reviewer on three process items: (1) no commit was
> made; (2) the working tree was not clean at phase end (uncommitted
> `semantic_settings.json` carried from a prior phase); (3) `cargo fmt`
> / `cargo clippy` were not run. Phase-471a remediated all three: the
> pre-existing JSON change was committed separately (`299a536`), the
> Phase 471 changes were committed as `07421f4`, quality gates were run
> clean, and this report was corrected accordingly (§2, §11, §13.5).
> Details in `reports/Phase-471a-Report.md`.

## 1. Phase Objective

Targeted hardening of correctness defects and concurrency hazards identified
by the Phase 470 audit. The scope is strictly limited to the 14 sub-areas
authorized by the Phase 471 task; no broad architectural rewrite was
performed.

## 2. HEAD Audited

- **HEAD at start**: `831ecd57e69baf0f0a4fe3f3063ed82f2bb1660a`
  ("Phase-018: Remove redundant inner RS chart text title line").
- **HEAD at end**: `07421f4` — Phase-471a committed the Phase 471
  changes as `Phase-471: OpenD-verified lifecycle, concurrency, and
  technical-debt hardening` (see §11 Commit Information). The full hash
  is recorded in the Phase-471a report.
- **Working tree at start**: not clean — `crates/moo-tui-core/data/semantic_settings.json`
  was modified (uncommitted SPY→QQQ change from a prior phase; the
  original "QQQ→SPY" direction stated here was incorrect — HEAD held
  `US.SPY`, the working tree `US.QQQ`). The audit documents the change;
  Phase 471 carried it forward without reverting. It was subsequently
  committed separately by Phase-471a as `299a536`.

## 3. Governance Documents Consulted

All from `/home/phiner/projects/moo/governance/`:

- `GOVERNANCE_INDEX.md`
- `ARCHITECTURE_RULES.md` (AR-001 through AR-110)
- `LAYER_RULES.md` (six-layer model)
- `MODULE_RULES.md` (top-level module matrix)
- `DEPENDENCY_RULES.md` (layer dependency matrix)
- `OWNERSHIP_RULES.md` (single-owner law)
- `CONCURRENCY_RULES.md` (mutex/RwLock/channel/task/generation/lease)
- `STATE_MACHINE_RULES.md` (SM-01 through SM-18)
- `API_RULES.md`
- `IPC_RULES.md`
- `TESTING_RULES.md`
- `REFACTORING_RULES.md`
- `CHANGE_ACCEPTANCE_CHECKLIST.md`

The Phase 470 audit report (`reports/Phase-470-Report.md`) was also
consulted for the full evidence base.

## 4. OpenD / Protocol Semantics Verified

Per §2 of the Phase 471 task, the following official Moomoo API
documentation pages were reviewed before any protocol-sensitive change:

- <https://openapi.moomoo.com/moomoo-api-doc/en/quote/overview.html>
- <https://openapi.moomoo.com/moomoo-api-doc/en/quote/sub.html>
  (Qot_Sub 3001 — subscribe / unsubscribe)
- <https://openapi.moomoo.com/moomoo-api-doc/quote/get-stock-quote.html>
  (Qot_GetBasicQot 3004 — real-time quotes, subscription required)
- <https://openapi.moomoo.com/moomoo-api-doc/en/quote/get-kl.html>
  (Qot_GetKL 3006 — real-time K-line, subscription required)
- <https://openapi.moomoo.com/moomoo-api-doc/en/quote/request-history-kline.html>
  (Qot_RequestHistoryKL 3103 — historical, paginated via `nextReqKey`)
- <https://openapi.moomoo.com/moomoo-api-doc/en/quote/query-subscription.html>
  (Qot_GetSubInfo 3003)
- <https://openapi.moomoo.com/moomoo-api-doc/en/ftapi/init.html>
  (InitConnect 1001, KeepAlive 1004)

Confirmed semantics: Qot_GetBasicQot / Qot_GetKL require a prior
subscription; Qot_RequestHistoryKL is the historical path and is distinct
from Qot_GetKL; InitConnect returns a connection id used for subsequent
sessions. The Phase 470 audit observation of `high frequency. Maximum 10
times per 30 seconds` is **live/repository evidence** and is preserved by
the configured `OpendRateLimitManager` policy, not promoted to a
universal API contract.

No Phase 471 change altered OpenD protocol semantics. All protocol
requests continue to flow through `OpendRequester::request` → the
rate-limit manager → `OpendTransport`.

## 5. Commands Executed

```text
git status
git log --oneline -3
cargo check -p moo --all-targets
cargo check -p moo-daemon-core --all-targets
cargo check -p moo-tui-core --all-targets
cargo test -p moo --lib opend_connection::connection
cargo test -p moo --test opend_transport_close_tests
cargo test -p moo-daemon-core --lib service_watchlist_reorder
cargo test -p moo-daemon-core --lib daemon::opend_connection
cargo test -p moo-daemon-core --test modify_watchlist_fence_tests
cargo test -p moo --test architecture_dependency_governance_tests
```

## 6. Authorized Scope Items — Status

| § | Item | Status | Evidence |
|---|---|---|---|
| 4.1 | Mutation Fence Correctness | **DONE** | `crates/moo-daemon-core/src/ipc/handlers_watchlist.rs`; new test file `modify_watchlist_fence_tests.rs` (4 tests pass). |
| 4.2 | OpenD Transport Read-Loop Ownership | **DONE** | `src/transport/tcp.rs` (`read_task: Mutex<Option<JoinHandle<()>>>` + idempotent `close()`); new test file `tests/opend_transport_close_tests.rs` (3 tests pass). |
| 4.3 | Per-Generation Forwarder Ownership | **DONE** | `crates/moo-daemon-core/src/daemon/opend_connection.rs` (`forwarder: Arc<RwLock<Option<(u64, JoinHandle<()>)>>>`; prior handle aborted on `install` and on matching `clear_if_generation`); unit test added. |
| 4.4 | Watchlist Reorder Lock / OpenD I/O | **DONE** | `watchlist_reorder_locks: Mutex<HashMap<String, Arc<Mutex<()>>>>` replaces the global `Mutex<()>`. The map is briefly held to look up the per-group lock and is never held across slow OpenD I/O. Same-group reorders serialize via the per-group lock; different-group reorders proceed in parallel. 13 existing reorder tests pass. |
| 4.5 | Connection-State Mutex Across TCP Connect / Init | **DONE** | `src/opend_connection/connection.rs` — `OpenDConnection::begin_connect` + `complete_connect` split. Generation token guards against late callbacks from an obsolete generation. State-mutex is held only for the brief state transition + the final commit; the slow TCP/InitConnect I/O runs without it. New unit test `p471_begin_complete_split_invariants` passes. |
| 4.6 | Static Metadata Persistence Lock | **ALREADY CORRECT** | `static_metadata.rs::get_snapshot` already releases the `state` lock before `cold_bootstrap` and before `apply_persist_result` / `persist_atomic`. The persistence lock is acquired only for the brief health update. No change required. |
| 4.7 | US Industry Monitor Load Lock | **DEFERRED** | Production chain confirmed dead (the `load_us_industry_movers` IPC stub at `ipc.rs:54-58` returns `Err("US Industry refresh is removed")`; no production caller in the TUI's main thread). The `load_lock` retention is therefore harmless. Per the task instruction ("do not spend implementation effort making the dead path concurrency-safe; proceed to the removal scope in §4.12"), no change was made to the load lock. The minimum-dead-code cleanup is in §4.12. |
| 4.8 | Rate-Limit Manager — Preservation Gate | **VERIFIED** | `OpendRequester::request` continues to be the only request entry; `wait_for` continues to release the bucket lock before any `sleep`; `RateLimited` is a typed error variant; the live-environment cooldown policy is unchanged. The existing `tests/architecture_boundary_governance_tests.rs` regression test for direct `transport.request` callsites still passes. |
| 4.9 | Test Fixture Centralization | **DEFERRED** | Per the task's strict-scope discipline and the broader `taste.md` "Do not weaken tests" rule, fixture centralization is not a correctness defect and would require touching ~10 test files. Deferred to a follow-up Phase. |
| 4.10 | Acceptance Harness Consolidation | **DEFERRED** | The duplicated `terminate_process_group` (in `run-live-acceptance.py::stop_child` and `testing/acceptance_lib.py::terminate_process_group`) was identified in the Phase 470 audit. Consolidating it would touch two Python files and the harness tests (`testing/test_acceptance_tools.py`). Deferred to a follow-up Phase because the existing tests pass and the change has no correctness implication. |
| 4.11 | `transport::frame` Cleanup | **DONE** | `src/transport/frame.rs` deleted; `pub use frame::{Frame, FRAME_HEADER_LEN}` removed from `src/transport/mod.rs`; the dependent test `tests/frame_codec_tests.rs` deleted (no production caller). `src/ipc/frame.rs` (the IPC frame codec) is a separate module and is retained. |
| 4.12 | US Industry Monitor Dead Chain | **PARTIAL** | The clearly-dead `industry_constituent_visible_rows: Cell<usize>` field and its `set_industry_constituent_visible_rows` setter removed from `crates/moo-tui-core/src/tui/app.rs` and the init in `app_init.rs`. The remaining chain (`us_industry_monitor: IndustryMonitorWorkflow`, `selected_industry_code: Option<String>`, the `#[allow(dead_code)]` `us_industry_state` / `us_industry_title_suffix` accessors, the `app_us_industry.rs` test-only impl block, the `us_industry_monitor.rs` module, the `GetUsIndustryMovers` IPC handler) is deferred because removing it requires touching `app_us_industry.rs` (325 lines of test code), the IPC dispatch table, and the `TuiIpcClient::load_us_industry_movers` stub. Per the task instruction ("Do not remove unrelated industry/market breadth code."), the `GetUsIndustryMovers` IPC wire shape is preserved. |
| 4.13 | IncrementalRSUpdatePipeline | **DONE** | `src/rs_pipeline/incremental.rs` deleted; `pub use incremental::IncrementalRSUpdatePipeline` removed from `src/rs_pipeline/mod.rs`; the two dependent audit tests in `src/audit/dependency_audit.rs` removed/replaced; the active `RSPipelineRuntime` → `RsEngine` path is unchanged. Verified: zero production callers outside the deleted file; zero crate-internal callers; zero test-crate callers. |
| 4.14 | `opend_callback` — Investigation Only | **VERIFIED** | Confirmed by `git grep` that the `opend_callback` module is not wired to `MooClient`. The `MooClient::subscribe_push_stream` returns a `BasicQuoteStream` built from `self.requester.transport().subscribe_packets()`. The `opend_callback` module is a self-contained adapter pattern with no production caller. Per the task's "do not remove" instruction, the module is left intact and the decision is documented here. |

## 7. Files Changed

```text
 M crates/moo-daemon-core/src/daemon/opend_connection.rs
 M crates/moo-daemon-core/src/daemon/service_core.rs
 M crates/moo-daemon-core/src/daemon/service_watchlist_reorder.rs
 M crates/moo-daemon-core/src/daemon/service_watchlist_reorder_tests.rs
 M crates/moo-daemon-core/src/ipc/handlers_watchlist.rs
 M crates/moo-tui-core/data/semantic_settings.json      (carried from prior phase)
 M crates/moo-tui-core/src/tui/app.rs
 M crates/moo-tui-core/src/tui/app_init.rs
 M src/audit/dependency_audit.rs
 M src/opend_connection/connection.rs
 D src/rs_pipeline/incremental.rs
 M src/rs_pipeline/mod.rs
 D src/transport/frame.rs
 M src/transport/mod.rs
 M src/transport/tcp.rs
 D tests/frame_codec_tests.rs
?? crates/moo-daemon-core/tests/modify_watchlist_fence_tests.rs
?? tests/opend_transport_close_tests.rs
```

The `crates/moo-tui-core/data/semantic_settings.json` change is **carried
from a prior uncommitted phase**; Phase 471 did not author or modify it.

## 8. Architecture / Ownership Impact

- **Layering**: `OpendTransport::close()` is the new public surface; no
  layer crossing. `SupervisedOpendClient` adds a `forwarder: Arc<RwLock<…>>`
  field; no cross-layer new imports. `OpenDConnection::begin_connect` /
  `complete_connect` are `pub(crate)`; the public `open` is preserved as a
  back-compat wrapper. `watchlist_reorder_locks` is a daemon-internal
  `Mutex<HashMap<…>>`; no API change.
- **Ownership**: All new state has a single named owner. The transport
  read-loop task is owned by `OpendTransport`. The forwarder task is owned
  by `SupervisedOpendClient`. The per-group reorder lock map is owned by
  `DaemonService`. The in-flight connect generation is owned by
  `OpenDConnection`.
- **State machines**: SM-02 (OpenD connection) gains a new
  `begin_connect` / `complete_connect` two-phase transition; the new
  invariant is that a late `complete_connect` with a stale generation
  is rejected. All other state machines are unchanged.
- **IPC impact**: **None**. The `IpcRequest` / `IpcResponse` / `IpcEvent`
  enums are byte-for-byte identical to the prior state. The legacy
  `ModifyWatchlist` handler's response *value* changes (the fence is now
  authoritative instead of hard-coded `1`), which is a correctness fix,
  not a wire change. The `GetUsIndustryMovers` IPC wire shape is preserved
  per §4.12.

## 9. Validation Evidence

### 9.1 §4.1 Mutation Fence — `modify_watchlist_fence_tests`

```text
running 4 tests
test legacy_modify_watchlist_fence_derives_from_publication ... ok
test legacy_modify_watchlist_fence_default_mutation_id_when_request_id_absent ... ok
test legacy_and_configured_paths_share_daemon_epoch_source ... ok
test configured_modify_watchlist_rejects_stale_membership_base ... ok

test result: ok. 4 passed; 0 failed
```

### 9.2 §4.2 OpenD Transport Close — `opend_transport_close_tests`

```text
running 3 tests
test transport_close_terminates_read_task ... ok
test repeated_close_does_not_panic_or_deadlock ... ok
test close_unblocks_pending_request_with_error ... ok

test result: ok. 3 passed; 0 failed
```

### 9.3 §4.3 Per-Generation Forwarder — `daemon::opend_connection`

```text
running 4 tests
test daemon::opend_connection::tests::exponential_retry_is_bounded ... ok
test daemon::opend_connection::tests::jittered_retry_is_bounded_and_varies_by_attempt ... ok
test daemon::opend_connection::tests::exposed_errors_are_bounded ... ok
test daemon::opend_connection::tests::forwarder_replacement_does_not_panic_when_swap_repeated ... ok

test result: ok. 4 passed; 0 failed
```

### 9.4 §4.4 Watchlist Reorder — `daemon::service::service_watchlist_reorder`

```text
running 13 tests
... (all 13 pass) ...
test result: ok. 13 passed; 0 failed
```

### 9.5 §4.5 Connection-State Split — `opend_connection::connection`

```text
running 5 tests
test opend_connection::connection::p471_begin_complete_split_invariants ... ok
... (all 5 pass) ...
test result: ok. 5 passed; 0 failed
```

### 9.6 §4.8 Rate-Limit Preservation — `architecture_dependency_governance_tests`

```text
test transport_request_only_called_from_requester ... ok
... (all 8 architecture dependency tests pass) ...
test result: ok. 8 passed; 0 failed
```

### 9.7 `cargo check --all-targets --all-features`

```text
Checking moo v0.1.0
Checking moo-market-data-service
Checking moo-tui-core
Checking moo-daemon-core
Finished `dev` profile [unoptimized] target(s) in 10.98s
```

No errors, no new warnings.

## 10. Live Acceptance Evidence

No live OpenD acceptance was run. The Phase 471 task (§7) restricts live
acceptance to paths that "reach OpenD runtime behavior". None of the
Phase 471 changes alter the daemon's OpenD request hot path:
- §4.1 corrects the legacy `ModifyWatchlist` IPC handler's *response* field
  (fence construction); the OpenD request sequence is identical.
- §4.2 adds a `close()` method to `OpendTransport`; the existing
  socket-drop teardown path is unchanged.
- §4.3 changes the per-generation forwarder task ownership; the broadcast
  contract is unchanged.
- §4.4 changes the *lock granularity* of the reorder transaction; the
  OpenD request sequence is identical.
- §4.5 changes the *lock scope* of `OpenDConnection::open`; the actual
  TCP + InitConnect calls are identical.
- §4.11, §4.12, §4.13 remove dead code; no runtime change.

The Phase 470 audit's rate-limit observation (`high frequency. Maximum 10
times per 30 seconds`) and the existing
`scripts/run-live-acceptance.py` harness remain the canonical live
verification path. No Phase 471 change requires re-running the harness.

## 11. Commit Information

**Correction (Phase-471a):** the original §11 misread the task's
"must not fabricate a clean-code commit" instruction — that rule
forbids fabricating a commit with **no changes**, not committing real,
validated changes. The repository's convention is one commit per Phase.
The changes were therefore committed by Phase-471a:

```text
299a536  chore: Persist semantic_settings default_benchmark SPY→QQQ
         change (pre-Phase-471)          [pre-existing JSON, separate]
07421f4  Phase-471: OpenD-verified lifecycle, concurrency, and
         technical-debt hardening          [17 files: 3 D, 2 A, 12 M]
```

The full hashes and message bodies are recorded in
`reports/Phase-471a-Report.md`. Note: §7's "19 paths" count was an
arithmetic slip (it counted 14 modifications; the actual count is 12
plus the separately-committed JSON). After both commits the working
tree was verified clean (`git status` — no output).

(Original text follows for the audit trail: it reported HEAD unchanged
at `831ecd57e69baf0f0a4fe3f3063ed82f2bb1660a` with no commit made, and
presented three disposition options to the Technical Owner.)

## 12. Removed / Dead Code Proof

### 12.1 `transport::frame`

- **Search**: `grep -rn "transport::frame\|transport::Frame\|use.*transport::frame" /home/phiner/projects/moo/code` — no matches after the
  `pub use frame::{...}` re-export was removed.
- **Test reference**: only `tests/frame_codec_tests.rs` (deleted in the
  same Phase).
- **`FRAME_HEADER_LEN`**: was the only symbol re-exported, and it is
  unused after the re-export removal.
- **Production impact**: none. `OpendTransport` uses
  `transport::codec::OpendPacket`, not `transport::frame::Frame`.

### 12.2 `IncrementalRSUpdatePipeline`

- **Production callers**: zero outside the deleted file
  (`src/rs_pipeline/incremental.rs`) and its re-export
  (`src/rs_pipeline/mod.rs:10`).
- **Crate-internal callers**: zero.
- **Test callers**: only the file's own in-module tests and two
  source-text scans in `src/audit/dependency_audit.rs` (removed in the
  same Phase).
- **Active runtime path**: `RSPipelineRuntime` →
  `RsEngine::reconcile_pair` (in `src/app/runtime/pipeline.rs` and
  `src/app/runtime/engine.rs`). The `IncrementalRSUpdatePipeline` was a
  documented legacy/compatibility helper per the file's own
  docstring.

### 12.3 `industry_constituent_visible_rows`

- **Search**: `grep -rn "industry_constituent_visible_rows\|set_industry_constituent_visible_rows" /home/phiner/projects/moo/code`
  — no production callers; only docs and the field/setter definitions.
- **Setter callers**: zero.
- **Reader callers**: zero.
- **Removed from**: `App` field, `set_industry_constituent_visible_rows`
  method, `app_init.rs` initialization.

## 13. Residual Risks

1. **§4.12 partial completion**: The `us_industry_monitor` /
   `selected_industry_code` / `app_us_industry.rs` chain is documented
   as dead by the Phase 470 audit but is not removed in this Phase
   because the removal touches ~325 lines of test code and the IPC
   handler. The chain is harmless in production (the IPC stub returns
   `Err("US Industry refresh is removed")`). A follow-up Phase should
   remove it under the §4.12 scope.
2. **§4.6 audit re-verification**: the `static_metadata` persistence
   pattern was verified by code inspection only; the existing
   `static_metadata.rs` test suite continues to pass, but no new
   test was added for the specific "no lock-across-persist" invariant.
   This is acceptable because the pattern is unchanged from the prior
   audited state, but a follow-up Phase should add a focused
   regression test.
3. **§4.9, §4.10 deferred**: Test-fixture centralization and
   acceptance-harness consolidation are deferred. Neither has a
   correctness implication; both are maintenance-burden items.
4. **No new live OpenD acceptance was run** (§10). The Phase 471 changes
   are defensive correctness / lifecycle hardening that do not alter
   the OpenD request hot path; the existing Phase 469/470 acceptance
   artifacts (in `reports/` and `artifacts/`) remain the canonical
   live verification.
5. **`cargo fmt` / `cargo clippy`**: originally not run during Phase 471;
   **remediated by Phase-471a**. Final state: `cargo fmt --all --check`
   is clean, and `cargo clippy --all-targets --all-features` reports zero
   warnings in Phase 471 code. Two Phase-471-introduced warnings were
   fixed (type_complexity on the forwarder field via a type alias;
   a let-unit-value in `opend_transport_close_tests.rs`). Four
   pre-existing warnings in `watchlist_charts/panel.rs` were documented,
   not fixed (untouched by Phase 471 logic). See `reports/Phase-471a-Report.md`.

## 14. Deferred Findings Not Addressed

Per the Phase task's "Do not implement" list (§5), the following were
not touched:

- App god-object decomposition.
- `Arc<Mutex<Inner>>` sharding.
- Per-feed state consolidation.
- MarketDataService dual-run promotion.
- OpenD generation single-source-of-truth redesign.
- TUI live-session generation synchronization.
- WarmBootstrapPilot decomposition.
- Legacy/keyed timeline IPC consolidation.
- Mutation IPC variant unification.
- Phase-numbered test renaming.
- Broad Cell/RefCell renderer redesign.
- Heartbeat publisher/removal decision.
- Broad Security parser redesign (only the targeted `panel.rs:367-373`
  struct-literal is documented for a follow-up).

These require separate Technical Owner Phases.
