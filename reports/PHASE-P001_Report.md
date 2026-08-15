# PHASE-P001 — POST-RS 100% CPU ROOT-CAUSE ATTRIBUTION

**Verdict:** `NOT READY — ROOT CAUSE NOT REPRODUCED`

This report supersedes the earlier short P001 report. This phase performed attribution only. No production behavior, diagnostic code, IPC contract, or configuration was modified.

## 21.1 Environment

| Item | Value |
|---|---|
| repository | `/home/phiner/projects/moo/code` |
| source commit | `6f987667c0914ebc8b0e035110b07f873cd3cf1c` |
| build mode | normal Cargo `dev` profile, canonical target reused |
| TUI binary | `moo-tui 0.1.0`, commit `6f987667`, rustc 1.95.0, x86_64 Linux |
| daemon binary | `moo-daemon 0.1.0`, commit `6f987667`, rustc 1.95.0, x86_64 Linux |
| terminal | PTY via `script`, host terminal `xterm-kitty` |
| TERM | `xterm-kitty` |
| graphics environment | Kitty-capable terminal; normal capability query path used |
| daemon/OpenD | daemon healthy; OpenD 10.8, protocol 1008 |
| market state | after-hours; historical session dated 2026-08-14 |
| configured group | custom `RustTest` |
| symbols | 7 visible watchlist symbols in the RS hydration batch; daemon watchlist contained the configured RustTest set |
| RS benchmark | configured QQQ path |
| historical bars | 389 initial points plus a 390th closing point per hydrated symbol; 2,723 RS points computed across 7 symbols |

No worktree, detached checkout, alternate `CARGO_TARGET_DIR`, target clean, or copied repository was used.

## 21.2 Exact reproduction

The normal user-facing launch path was exercised:

```bash
scripts/start-daemon.sh
scripts/start-tui.sh --group RustTest
```

The TUI was run in a PTY so crossterm and Kitty capability behavior were active. CPU sampling began before the TUI entered the chart/RS path for each run.

The stop condition was reached after these attempts:

- **5 cold daemon/TUI starts attempted.** Four produced a TUI PID during the sampling window; cold run 1 was still in startup/launch transition when the PID lookup occurred.
- **5 warm TUI starts completed.**
- The RS/chart path was entered on all successful TUI starts; the current application exposes the RS/chart panels on the normal dashboard path.
- One longer stable run was sampled for approximately 35 seconds after the initial 8-second startup allowance, including the post-hydration period and more than 30 seconds of steady state.

Tools used:

```bash
pidstat -t -p <tui-pid> 1
ps -L -p <tui-pid> -o pid,tid,pcpu,stat,comm
MOO_TIMELINE_REFRESH_TRACE=1 RUST_LOG=warn scripts/start-tui.sh --group RustTest
perf record -F 99 -g -p <pid> -- sleep 15
samply record -p <pid> --save-only -o /tmp/phase-p001-samply.json --duration 15
python3 scripts/gdb_sample_profile.py <pid> --duration 8 --interval .5 --output /tmp/phase-p001-gdb.txt
strace -ff -tt -T -p <pid> -e trace=epoll_wait,epoll_pwait,poll,ppoll,read,ioctl,nanosleep,clock_nanosleep,futex
```

The sustained approximately 100% CPU condition did not occur in any of the 10 successful current-code starts. The short startup bursts were bounded and did not persist after visual stabilization.

## 21.3 Timeline

The normal trace did not expose every requested T0–T11 marker, so timestamps below are limited to markers actually captured. `T0` is the process trace-start marker. Times are UTC wall-clock timestamps from the trace output.

| Marker | Observed evidence |
|---|---|
| T0 process start | `00:30:27.796856` (`TRACE_SESSION_BEGIN`) |
| T1 first visible frame | terminal entered alternate screen immediately after T0; exact first-frame marker was not enabled by the normal trace filter |
| T2 membership applied | before first live summaries; exact membership marker was not emitted in this trace mode |
| T3 live session connected | live updates were visible in subsequent summaries; exact connected marker was not emitted |
| T4 history/timeline fetch | timeline snapshots began at `00:30:31.488896` |
| T5 historical compute | background hydration completed before `00:30:37.297948`; compute-start marker was not emitted |
| T6 batch emitted | inferred immediately before the captured install marker; exact emit marker unavailable |
| T7 batch applied | `00:30:37.297948`, `RS_BATCH_INSTALL`, 2,723 points, one commit, one revision bump |
| T8 first graphics/render-key inspection | `00:30:37.301457`, stable timeline render-key state records |
| T9 graphics result | no graphics worker result counter exists in the current default trace; no repeated draw/result cycle was observed |
| T10 visually stable | approximately `00:30:40` after the batch; render-key records remained unchanged |
| T11 CPU stabilized | pidstat remained approximately 1% process CPU; no saturation window occurred |

The trace showed repeated timeline render-key **inspection** for stable keys, but not a continuous terminal draw loop. The one-second-style event-loop summaries reported low iteration rates (typically 8–23 iterations across roughly 1–3 seconds, and 231 iterations across a 24.4-second interval), not hundreds or thousands per second.

## 21.4 CPU ownership

### Long stable run

| Process | Thread/TID | Role | Before RS | During history | After visual stable | Notes |
|---|---:|---|---:|---:|---:|---|
| moo-tui | 20597 | main/UI | not separately captured | included in 1.06% process average | 0.51% main-thread average | blocks in crossterm polling when idle |
| moo-tui | 20618–20621 | Tokio workers | 0 | 0 | 0 | parked/idle |
| moo-tui | 20623 | feature/live worker | 0 | low | 0.31% sampled average | not sustained |
| moo-daemon | daemon PID varied by run | daemon runtime | low | low | 0–0.2% in sampled run | no daemon hot thread |

### Repeated-start CPU results

The pidstat averages from the four sampled cold starts were approximately **0.0%, 2.5%, 2.24%, and 4.5%** process CPU, with the higher values occurring during bounded startup work. The five warm-start averages were approximately **1.75%, 6.73%, 3.50%, 1.00%, and 5.50%**. These are startup-window samples taken after a five-second allowance, not sustained post-stabilization saturation. The long stable run averaged **1.06%**.

No TUI or daemon process/thread satisfied the “sustained hot thread” gate. Therefore there is no valid hot process/TID attribution for the reported 100% symptom.

## 21.5 Stack sampling

`perf` and `samply` were attempted during the normal run but were blocked by host policy:

```text
/proc/sys/kernel/perf_event_paranoid = 3
```

The host requires a lower setting or CAP_PERFMON/CAP_SYS_PTRACE for non-root sampling. No perf or samply profile is claimed.

The repository's GDB fallback did attach successfully during a current-code stable run and collected 1,272 frames across 10 samples. It showed the idle path:

```text
moo_tui_core::tui::app::App::run
→ crossterm::event::poll
→ crossterm::event::poll_internal
→ mio::poll::Poll::poll
→ epoll_wait
```

Feature workers were parked in `std::sync::mpsc::Receiver::recv`; Tokio workers were parked in condvar/epoll waits. These are not hot-window samples. Required 50–100 stack samples of a sustained hot thread were impossible because no hot thread existed in the reproduction.

Grouped sampled application frames from the idle fallback are therefore diagnostic only:

| Application frame/category | Samples | Interpretation |
|---|---:|---|
| `App::run` / crossterm poll / epoll wait | 8 main-thread samples | idle blocking path |
| mutation/reorder/membership receiver waits | 10 each | parked workers |
| Tokio runtime park/epoll | 7–13 depending on frame | parked runtime |
| RS compute | 0 sustained samples | no hot compute window |
| graphics rasterization | 0 sustained samples | no hot graphics window |

## 21.6 PERF1S counters

The current production diagnostic trace was enabled with `MOO_TIMELINE_REFRESH_TRACE=1`. It provides bounded interval summaries for loop/draw/RS counters but does not expose the full P001 counter set. No per-point logging was added because the real high-CPU condition was not reproduced.

Representative captured intervals from the long run:

| Interval | loop iterations | draw requests | terminal draws | idle iterations | live-drain changes | RS points | RS commits | RS revisions |
|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 1.21s | 5 | 3 | 3 | 3 | 0 | 0 | 0 | 0 |
| 2.32s | 23 | 3 | 3 | 20 | 2 | 0 | 0 | 0 |
| 2.24s | 22 | 3 | 3 | 19 | 1 | 0 | 0 | 0 |
| 1.33s | 13 | 1 | 1 | 12 | 0 | 2,723 | 1 | 1 |
| 24.45s | 231 | 1 | 1 | 230 | 0 | 2,723 | 1 | 1 |
| 3.42s | 34 | 2 | 2 | 32 | 0 | 2,723 | 1 | 1 |

Counters are interval deltas except the RS point/commit/revision fields, which are cumulative health values. The 24.45-second stable interval is the key quiescence evidence: one draw, zero live-drain changes, one historical RS batch total, and 230 idle iterations.

The following required counters were **not available** in the current default diagnostic mode and were not added because S1 was reached before a hot path existed: graphics enqueue/job/result counters, terminal event-type counters, lifecycle reason counters, intraday series build counters, detailed daemon lease counters, and full PERF1S output for every required field. They are consequently recorded as `not instrumented`, not as fabricated zeroes.

### Required measurement summary

| Metric | Before RS | During high CPU | 30s after stable |
|---|---:|---:|---:|
| moo-tui CPU | not separately isolated | 0 — no high-CPU window | 1.06% |
| moo-daemon CPU | low | 0 — no high-CPU window | 0.20% sampled daemon run |
| hottest TUI thread CPU | not separately isolated | 0 — no hot thread | 0.51% |
| hottest daemon thread CPU | not separately isolated | 0 — no hot thread | below 0.2% |
| main loop iterations/sec | startup intervals varied | 0 — no high-CPU window | approximately 9.5/sec in 24.45s interval |
| terminal events/sec | 0 observed | 0 | 0 |
| live session starts/sec | not instrumented | 0 — no high-CPU window | not instrumented; no reconnect observed |
| IPC connects/sec | not instrumented | 0 — no high-CPU window | no repeated reconnect observed |
| membership refresh/sec | not instrumented | 0 — no high-CPU window | no repeated refresh observed |
| timeline watch requests/sec | not instrumented | 0 — no high-CPU window | no continuous watch loop observed |
| candle requests/sec | not instrumented | 0 — no high-CPU window | no repeated history request observed |
| RS batches/sec | 0 before batch | 0 — no high-CPU window | 0 after the one batch |
| RS store transactions/sec | 0 before batch | 0 — no high-CPU window | 0 after the one transaction |
| RS revisions/sec | 0 before batch | 0 — no high-CPU window | 0 after the one revision |
| intraday revisions/sec | not instrumented | 0 — no high-CPU window | not instrumented |
| series builds/sec | not instrumented | 0 — no high-CPU window | not instrumented |
| graphics enqueues/sec | not instrumented | 0 — no high-CPU window | not instrumented |
| graphics jobs/sec | not instrumented | 0 — no high-CPU window | not instrumented |
| graphics results applied/sec | not instrumented | 0 — no high-CPU window | not instrumented |
| protocol creates/sec | not instrumented | 0 — no high-CPU window | not instrumented |
| draw requests/sec | approximately 2.5 in first interval | 0 — no high-CPU window | approximately 0.04/sec in 24.45s interval |
| actual terminal draws/sec | approximately 2.5 in first interval | 0 — no high-CPU window | approximately 0.04/sec in 24.45s interval |

## 21.7 Hypothesis elimination

| Hypothesis | Result | Evidence |
|---|---|---|
| H1 lifecycle/reconnect/subscription feedback | not confirmed | no repeated reconnect or live-session cycle appeared; no high-CPU run to correlate |
| H2 graphics request/result/draw feedback | not confirmed | stable render-key records and one draw over 24.45s; graphics-specific counters/isolation unavailable |
| H3 event-loop wake storm | rejected for current reproduction | crossterm repeatedly blocked in ~100ms epoll waits; approximately 9.5 loop iterations/sec after stable |
| H4 hidden downstream fan-out | partially bounded, not root attribution | one RS batch, one commit, one public revision, 2,723 computed points; detailed downstream counters unavailable |
| H5 RS compute itself | rejected as sustained cause in current run | one bounded batch completed; no post-batch CPU saturation |
| H6 daemon timeline/OpenD loop | not confirmed / unlikely in current run | daemon remained cool and no timeline/OpenD storm was observed |

## 21.8 Binary isolation results

H1–H4 controlled binary isolation was **not run**. The phase requires those isolations only after the real sustained high-CPU condition is reproducible. Running diagnostic suppressions against a non-failing path would not identify the original cause and would violate the no-speculation rule.

| Isolation | Result |
|---|---|
| H1 suppress RS graphics scheduling | not run — no high-CPU window |
| H2 stop live session after hydration | not run — no high-CPU window |
| H3 Kitty versus Braille/text | not run — no high-CPU window |
| H4 static stable-state idle | partially represented by the 24.45s no-input run; CPU remained ~1%, not saturated |

## 21.9 Proven causal chain

No repeating high-CPU causal chain was proven.

The only proven current-code steady-state chain is the non-failing path:

```text
no semantic update
→ App::run calls crossterm::event::poll
→ mio waits in epoll_wait for approximately 100ms
→ timeout / idle iteration
→ no draw request
→ repeat at approximately 9.5 iterations/sec
```

This chain quiesces and cannot explain sustained 100% CPU.

The one observed RS path was bounded:

```text
389/390 historical points per symbol
→ one RS hydration result
→ one batch install
→ 2,723 points computed across 7 symbols
→ one store commit
→ one public revision bump
→ bounded draw/render-key inspection
→ stable idle state
```

The repeating edge from the reported failure is therefore unknown.

## 21.10 Proposed next-phase repair boundary

None is authorized. No module, state transition, or invariant can be selected as a repair boundary from this phase without a hot-thread and feedback-edge measurement.

If the original failure is reproduced in a future run, the next investigation should first add low-overhead `MOO_PERF_DIAG=1` interval counters for lifecycle reasons, graphics request keys/results, event-type counts, and downstream series/protocol work before any fix is designed.

## 21.11 Readiness verdict

**NOT READY — ROOT CAUSE NOT REPRODUCED**

P001 must not produce a root-fix commit and PHASE-P002 must not begin. The current evidence demonstrates bounded after-hours RS hydration and a blocking idle event loop, but it does not identify the reported sustained 100% CPU owner or its repeating feedback edge.

## Artifacts and cleanup

Raw diagnostic output was retained outside the repository under `/tmp/phase-p001-post/` and `/tmp/phase-p001-*`:

- cold and warm per-thread pidstat files;
- long-run pidstat and PERF1S trace output;
- GDB fallback stack samples;
- bounded strace output;
- launch logs and timeline output.

No raw runtime traces were committed. The daemon was stopped after testing. No production files were changed.
