# moo-daemon Lifecycle Commands (000S.10)

`moo-daemon` is a background service with binary-owned lifecycle commands. The
daemon process owns the OpenD supervisor, MarketDataService, IPC socket,
resident caches, subscriptions, log lifecycle, graceful shutdown, and PID/runtime
state. The TUI is connect-only: it never starts or stops the daemon.

## Commands

```bash
moo-daemon start                 # background service; returns after real IPC readiness
moo-daemon start --foreground    # foreground debugging (same as `moo-daemon run`)
moo-daemon run                   # foreground debugging (same runtime as background)
moo-daemon status                # running / stopped / degraded
moo-daemon stop                  # graceful shutdown, bounded, verified cleanup
moo-daemon restart               # graceful stop then readiness-confirmed start
moo-daemon logs                  # print the daemon log (bounded tail)
moo-daemon logs --tail N         # last N lines
moo-daemon logs --follow         # follow appended lines
moo-daemon --version             # version line
```

Project wrappers:

```bash
scripts/start-daemon.sh [--foreground]   # thin wrapper -> moo-daemon start
scripts/stop-daemon.sh                   # thin wrapper -> moo-daemon stop
scripts/start-tui.sh                     # connect-only TUI launcher
```

`scripts/run-local.sh` is a development convenience only; it does not define
normal lifecycle semantics and is not production tooling.

## Runtime paths

| Item | Default | Override |
|---|---|---|
| Runtime directory | `$XDG_RUNTIME_DIR/moo`, fallback `/tmp/moo-$UID` | `MOO_DAEMON_RUNTIME_DIR`, `--runtime-dir` |
| Log file | `$XDG_STATE_HOME/moo/logs/moo-daemon.log`, fallback `~/.local/state/moo/logs/moo-daemon.log` | `MOO_DAEMON_LOG_PATH`, `--log-path` |
| IPC socket | `/tmp/moo.sock` (unchanged) | `MOO_IPC_SOCKET_PATH` (existing), `--socket` |
| Subscription state | `data/subscriptions.json` (unchanged) | `MOO_SUBSCRIPTION_STATE_PATH` |

Runtime files (all mode 0700 directory, 0600 files, current-user owned):

```text
moo-daemon.pid              atomic identity record (pid, token, start time, socket, log)
moo-daemon.lock             exclusive O_EXCL marker held while the daemon is alive
startup-status.json         starting/ready state with pid, socket, log, opend state
```

Configuration precedence: CLI arguments > environment variables > config file
(`config/moo.toml` or `$MOO_CONFIG`) > defaults. The background child receives
the same effective environment and resolved paths as the launcher.

## Exit codes

```text
0  success
2  usage or config error
3  duplicate active daemon (start) / not running (status, stop)
4  child exited before readiness (start) / stale state (status, stop)
5  startup timeout (start) / degraded (status)
6  stop refused ambiguous ownership
7  stop timeout / still running
8  logs: no log file
```

## Process and PID safety

PID files are never authoritative on their own. Every action verifies:

- the recorded pid is alive;
- `/proc/<pid>/comm` is `moo-daemon`;
- `/proc/<pid>/stat` start time matches the recorded start time (PID-reuse guard).

Stale PID files are cleaned only after that proof. `stop` refuses ambiguous
ownership (a pid that exists but is not a matching daemon) and never kills an
unrelated process. A second `start` while an instance is active is rejected
without unlinking the active socket; a stale (refused) socket is removed only
after the live-owner probe proves no listener.

## Graceful shutdown

`stop` sends SIGTERM; the daemon's existing signal-owned shutdown path runs
(drain tasks, OpenD supervisor stop, persist subscriptions, socket cleanup,
runtime-state cleanup). `stop` waits bounded (default 15s,
`MOO_DAEMON_STOP_TIMEOUT_MS`), verifies process exit and state removal, and
never claims success on timeout. Escalation is disabled by default; set
`MOO_DAEMON_STOP_ESCALATE=1` to allow SIGKILL after the timeout.

## Readiness

`start` returns only after a real IPC `GetStatus` probe succeeds against the
socket (not a sleep). Bounded by `MOO_DAEMON_START_TIMEOUT_MS` (default 30s).
On timeout the launcher terminates its own child and cleans partial state.

## Crash recovery

- SIGKILL/force kill leaves the socket and runtime files behind; the next
  `start` proves the stale socket has no listener, removes it, clears the stale
  lock, and starts fresh.
- A stale PID file from a dead daemon is cleaned on `start`/`status`/`stop`.

## Multi-instance

One daemon per runtime socket/profile. Independent profiles require distinct
`MOO_IPC_SOCKET_PATH`, `MOO_DAEMON_RUNTIME_DIR`, `MOO_DAEMON_LOG_PATH`, and
subscription state; no global single-daemon lock is imposed.

## TUI behavior

`moo-tui` never launches, stops, or deletes daemon state; it connects,
reconnects after daemon restart, and exits independently. Repeated attach/detach
does not affect daemon PID or resident state.

## Foreground debugging

`moo-daemon run` (or `start --foreground`) remains attached to the terminal,
streams logs to stderr, and preserves the existing SIGTERM/ctrl-c handling.

## systemd

systemd integration is optional future work; the native commands are the
supported lifecycle and require no process manager.

## Diagnostic hooks (tests only)

`MOO_DAEMON_STARTUP_DELAY_MS` and `MOO_DAEMON_SHUTDOWN_DELAY_MS` delay
startup/shutdown deterministically for lifecycle timeout tests. They are
inert unless set and are not used in normal operation.
