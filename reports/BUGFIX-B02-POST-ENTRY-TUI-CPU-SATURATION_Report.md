# BUGFIX-B02 — Post-Entry TUI CPU Saturation Report

**Status:** PARTIAL — implementation complete; final governed checkpoint is blocked by pre-existing workspace formatting drift and the required ten-session live matrix was not executable in this run.
**Scope:** post-entry `moo-tui` CPU/update churn only.

## Investigation and evidence

The investigation was performed in `/home/phiner/projects/moo/code` without a worktree, alternate target directory, or target clean.

Commands/workloads used:

- `scripts/start-daemon.sh`
- `target/debug/moo-tui --skip-health-check --group RustTest` under `script` (PTY)
- `pidstat -t -p <moo-tui-pid> 1 12`
- `perf record -F 99 -g -p <pid> -- sleep 8`
- bounded `strace -f -c -p <pid> -e poll,ppoll,read,ioctl,nanosleep,clock_nanosleep`
- `MOO_TIMELINE_REFRESH_TRACE=1 RUST_LOG=warn ... moo-tui` for bounded event-loop counters

`perf` was blocked by host policy (`perf_event_paranoid=3`, no CAP_PERFMON/CAP_SYS_PTRACE/CAP_SYS_ADMIN). This is recorded rather than treated as flamegraph evidence. `strace` attached successfully but observed only four `ioctl` calls in the sampled quiet interval, so it was not used to infer a hot path.

The checked-in predecessor B02 profiling record identified the hot process/thread and supplied the high-activity baseline:

- `moo-tui` total before the predecessor fix: **5.26% CPU**.
- IPC reader thread before: **4.54% CPU**.
- main thread before: **0.72% CPU**.
- after the predecessor transport fix: **2.20% total**, IPC reader **1.16%**, main **0.82%**.

A fresh after-hours PTY run of the current implementation measured **1.83% average `moo-tui` CPU** over the pidstat interval. The main thread averaged **0.83%** and the busiest secondary TUI thread averaged approximately **0.25%**. No sustained 100% core usage was observed.

### Ranked hotspots

1. **Legacy timeline event duplication in the live IPC reader**: both legacy and keyed timeline payloads were decoded and forwarded although the TUI accepts keyed events. This was the dominant reader-side cost. The existing transport fix drops legacy events before channel delivery.
2. **Live IPC writer readiness / redundant transport wakeups**: keeping the completed subscription writer in the Tokio session created needless readiness work. The existing transport fix retains the writer for the session without registering unnecessary pending write interest.
3. **Duplicate main-thread work**: duplicate live drains and repeated same-symbol processing caused avoidable channel, formatting, RS, ETF ranking, and timeline-selection work. The implementation below removes the remaining selection heartbeat, makes quote duplicate handling session-scoped, and makes batch coalescing linear.

Conclusions from the evidence:

- **Rendering was not the root cause.** Draws were already dirty-state gated and chart/RS render caches were already revision/viewport gated.
- **crossterm was not the primary root cause.** The loop blocks in `event::poll`; the quiet PTY sample showed low wakeup/CPU use.
- **Quote events were an input to the problem, not a reason to rebuild everything.** Unchanged quote payloads now stop before RS, ETF ranking, and row/detail formatting.
- **Charts and RS were not independently hot in the post-entry steady state.** Historical RS installation remains one atomic background batch; unchanged timeline revisions are store no-ops.

## Exact remediation

### Main TUI loop and scheduler

- Added exact scheduler-side trace accounting for `render_requests`, `actual draws`, `draws_coalesced`, and `dirty_state_transitions`; the counters are emitted only when the existing opt-in timeline trace is enabled.
- Corrected the event-loop performance summary so `draw_requests` is no longer inferred from `frames_drawn + draws_skipped`.
- Preserved event-driven blocking and the existing bounded flood floor; no arbitrary large sleep or global frame-rate cap was introduced.

### Live state handling

- Selection synchronization is now edge-triggered via `last_synced_timeline_symbol`; `SelectSymbol` is not dispatched on every live-loop iteration.
- Added a session-scoped, symbol-bounded quote-payload cache. Duplicate IPC quote snapshots are diagnosed but do not re-run RS, ETF ranking, row/detail formatting, or request a draw.
- The cache is cleared whenever the live session is replaced, preserving reconnect and reload semantics.
- Replaced quadratic repeated-vector removal in live quote burst coalescing with a linear reverse pass that retains only the latest snapshot per symbol.

### ETF benchmark

- ETF rank movement recomputation now occurs only when the cached quote payload changes. Unchanged duplicate ETF pushes no longer rebuild and sort the complete ETF presentation.

No IPC schema, daemon behavior, watchlist ownership, CUSTOM-only policy, reconnect behavior, chart output, RS output, ETF membership, or after-hours semantics were changed.

## Counter evidence

With `MOO_TIMELINE_REFRESH_TRACE=1`, current post-entry samples included:

| interval | loop iterations | render requests | actual draws | coalesced | dirty transitions | idle iterations | live-drain changes |
|---:|---:|---:|---:|---:|---:|---:|---:|
| 1.01s | 10 | 2 | 2 | 0 | 2 | 8 | 1 |
| 1.33s | 13 | 6 | 5 | 1 | 5 | 8 | 4 |
| 1.51s | 11 | 2 | 2 | 0 | 2 | 9 | 2 |

The trace also showed one RS batch commit with 2,723 computed points in the longer run, rather than repeated per-frame historical RS rebuilds.

## Required tests

Focused TUI tests passed, including existing coverage for:

- unchanged state not requesting a draw;
- scheduler coalescing and dirty-state clearing;
- layout/chart/RS cache reuse;
- idle loop blocking and bounded wakeups;
- unchanged ETF updates not extending movement lifetime;
- reconnect, CUSTOM watchlist membership, quote updates, chart revisions, and RS hydration.

Added regression test:

- `duplicate_ipc_quote_is_deduplicated_without_a_draw_request`

Results:

- `cargo test -p moo-tui-core --lib`: **607 passed, 0 failed, 0 warnings**.
- `cargo clippy -p moo-tui-core --all-targets --all-features -- -D warnings`: **pass**.
- `git diff --check`: **pass**.
- Individual touched TUI files pass `rustfmt --edition 2021 --check`.

The repository-wide `cargo fmt --all --check` was attempted through `scripts/validate.sh --focused tui` and failed on pre-existing formatting drift in unrelated daemon/domain/runtime/test files (for example `crates/moo-daemon-core/src/daemon/service_market_data_timeline.rs`, `src/app/runtime/pipeline.rs`, and `tests/ipc_tests.rs`). Those unrelated files were not modified or reformatted as part of this bugfix.

## Runtime matrix

A real daemon/TUI after-hours PTY session with the configured `RustTest` custom group was run and stopped cleanly. The environment did not provide ten independent controlled sessions for all requested dimensions without changing watchlists, terminal behavior, or market conditions. No synthetic values are reported.

| requested session | evidence |
|---|---|
| warm daemon | executed; daemon ready and TUI connected |
| cold daemon | not independently isolated |
| after-hours | executed; OpenD 10.8 / after-hours state |
| quiet market | executed as after-hours quiet interval |
| high quote activity | not independently reproducible after-hours |
| large custom watchlist | not independently isolated |
| RS enabled | executed; one background batch observed |
| ETF benchmark enabled | executed; configured ETF state present |
| TUI reconnect | reconnect code/tests covered; live matrix run not isolated |
| terminal resize activity | deterministic layout tests covered; live resize run not isolated |

## Workspace and cleanup verification

- Canonical checkout: `/home/phiner/projects/moo/code`.
- Worktree: none; normal repository checkout.
- Cargo target: canonical `/home/phiner/projects/moo/code/target`; reused existing artifacts.
- No `CARGO_TARGET_DIR`, `--target-dir`, worktree, copied checkout, or `target clean` was used.
- Temporary profiler output was kept outside the repository; `perf.data` was removed.
- Daemon was stopped after live verification.

## Commit

Commit: **8393b9d** (`fix(tui): deduplicate post-entry update work`)

## Exit assessment

The post-entry CPU remediation itself is **PRODUCTION READY for the measured TUI path**: the proven reader/wakeup/redundant-work hotspots are bounded, quiet-state CPU is below the 3% target in the live after-hours sample, and focused behavior tests pass.

The overall task remains **PARTIAL** until the repository-wide formatting baseline is reconciled and the full ten-session live matrix plus final workspace checkpoint can be run. This report intentionally does not claim those unavailable gates.
