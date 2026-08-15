# PHASE-P001 — Root Cause Attribution Report

**Status:** BLOCKED — sustained 100% CPU was not reproduced on the current checkout; therefore the actual hot-thread feedback loop is not proven and PHASE-P002 must not begin.

## Scope and change control

This was an investigation-only run. No production source, configuration, IPC contract, or behavior was modified for P001. The only new repository artifact is this report. Existing HEAD already contains the prior B02 remediation (`f064841`); that prior work is treated as the test subject, not as new P001 evidence.

Workspace used:

- canonical checkout: `/home/phiner/projects/moo/code`
- no Git worktree
- no alternate `CARGO_TARGET_DIR`
- no target clean

## Reproduction attempt

The real launch path was exercised:

```text
scripts/start-daemon.sh   # daemon was already warm and ready; existing instance was reused
scripts/start-tui.sh --group RustTest
```

The TUI was run inside a PTY using `script`. The configured `RustTest` custom group was used, with OpenD 10.8 connected and the RS/ETF-enabled application path. The daemon was stopped after collection.

The sustained 100% CPU symptom did **not** occur. The TUI remained below 1% process CPU in the long pidstat sample, with a measured average of **0.63%**. The daemon averaged **0.20%** in a separate sample.

The TUI process and thread sample showed no hot thread:

- TUI process average: **0.63%**.
- main thread average: **0.25%** in the attached run.
- Tokio worker and feature worker threads were approximately **0.00%** each in the aggregate sample.
- No process or thread sustained a full core.

This is a valid negative reproduction result, not evidence that the original symptom never existed.

## Wakeup evidence

Bounded `strace` was attached to the TUI process:

```text
strace -ff -tt -T -p <pid> \
  -e trace=epoll_wait,epoll_pwait,poll,ppoll,read,ioctl,nanosleep,clock_nanosleep,futex
```

The main TUI thread repeatedly blocked in `epoll_wait` with approximately 100 ms timeouts:

```text
epoll_wait(13, [], 3, 100) = 0 <0.1003>
epoll_wait(13, [], 3, 100) = 0 <0.1003>
epoll_wait(13, [], 3, 100) = 0 <0.1003>
```

The sampled trace contained roughly 1,022 wait records and did not show a persistent immediate-return wakeup loop. The Tokio event-loop threads likewise blocked in epoll/condvar waits. This rules out a continuously ready crossterm/epoll descriptor for this reproduction, but does not rule it out under the original failing workload.

## Stack evidence

`perf` and `samply` were attempted:

```text
perf record -F 99 -g -p <pid> -- sleep 15
samply record -p <pid> --save-only -o /tmp/phase-p001-samply.json --duration 15
```

Both were blocked by the host policy:

```text
/proc/sys/kernel/perf_event_paranoid = 3
```

The reported policy requires a lower setting or CAP_PERFMON/CAP_SYS_PTRACE. No perf or samply profile is claimed.

As an approved fallback, the repository's existing GDB sampler was used:

```text
python3 scripts/gdb_sample_profile.py <pid> \
  --duration 8 --interval .5 --output /tmp/phase-p001-gdb.txt
```

It collected 1,272 stack frames across ten samples. The main thread consistently appeared in the blocking path:

```text
moo_tui_core::tui::app::App::run
  -> crossterm::event::poll
  -> crossterm::event::poll_internal
  -> crossterm ... UnixInternalEventSource::poll
  -> mio::poll::Poll::poll
  -> epoll_wait
```

Feature workers were parked on `std::sync::mpsc::Receiver::recv`, and Tokio workers were parked in Tokio condvar/epoll waits. No stack was sampled while a high-CPU condition existed, so this is idle-path stack evidence only and cannot satisfy hot-stack attribution.

## Existing historical evidence versus P001 proof

The predecessor B02 commit records a historical measurement of approximately 5.26% TUI CPU, with the IPC reader at 4.54%, and reports legacy timeline duplication, writer readiness, and redundant drain work as causes. That is useful prior evidence, but P001's requirement is to identify the actual root cause of the reported sustained 100% CPU after entering the RS screen with stack samples and a demonstrated wakeup chain. The current run did not reproduce that symptom, and the available host policy prevented perf/samply sampling.

Accordingly:

- **Hot process:** not demonstrated for the reported failure; current run's TUI was cool.
- **Hot thread:** not demonstrated.
- **Hot stack:** not captured; the captured stack was the idle crossterm wait path.
- **Causal feedback loop:** not demonstrated.
- **crossterm, rendering, quotes, charts, RS, Tokio, and daemon event frequency:** not causally ranked for the original 100% symptom by this phase.

The only proven causal chain from this run is the non-failing idle chain:

```text
App::run -> crossterm::event::poll(100ms) -> mio epoll_wait -> timeout
```

That chain blocks rather than spins and therefore cannot explain sustained 100% CPU.

## Measurements retained outside the repository

The bounded diagnostic files are outside the repository under `/tmp/phase-p001-*`, including pidstat, per-thread samples, strace output, and the GDB stack sample. They are not committed because they contain machine-specific runtime evidence and the task does not authorize raw traces as repository artifacts.

## Validation and cleanup

- No production behavior changes were made for P001.
- The daemon was stopped after the run.
- No generated profiler file was left in the repository.
- Worktree status was clean before adding this report.

## Exit assessment

**P001 exit criteria: NOT MET.** The symptom must be reproduced under the actual failing RS-screen scenario, then sampled while the CPU is sustained high. Until a hot process/thread, stack samples, counters, and a repeated wakeup feedback chain are captured, no root cause is attributed and no PHASE-P002 optimization should be implemented.
