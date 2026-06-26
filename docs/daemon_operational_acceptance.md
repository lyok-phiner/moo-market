# Daemon Operational Acceptance

## Overview

This document describes how to verify that the `moo-daemon` is operating correctly in a production-like environment.

## Prerequisites

- OpenD server running and accessible (default `127.0.0.1:11111`)
- Built daemon binary: `cargo build --bins`
- Supported symbols in the configured watchlist (e.g., `US.AAPL`, `US.NVDA`)

## Normal startup

```bash
cargo run --bin moo-daemon
```

Expected log output includes:

```
daemon configuration loaded
OpenD InitConnect completed
watchlist bootstrap completed
Startup feed acquisition completed
L4 push router started
IPC server listening
```

## Running the acceptance probe

With the daemon running:

```bash
cargo run --example phase163_operational_acceptance_probe
```

Expected output:

```
=== GetStatus ===
diagnostics.startup_feed_force_fail = false
startup_feed = Success
  total_candidates   = 2
  watchlist_candidates = 2
  restored_candidates  = 0/2
  open    = 0/2
  closed  = 2/0
  unknown = 0
  fallback = 0
  subscribed = 0/2
  skipped    = 2/0
  decisions:
    US.AAPL: state=Closed source=OpenD action=SkipAutoSubscribe raw_state=Some(10)
    US.NVDA: state=Closed source=OpenD action=SkipAutoSubscribe raw_state=Some(10)

=== GetCandlesView ===
symbol: US.AAPL
  3m   ok bars=100 ...
  15m  ok bars=100 ...
  1h   ok bars=100 ...
symbol: US.NVDA
  3m   ok bars=100 ...
  15m  ok bars=100 ...
  1h   ok bars=100 ...

---
probe_result: ACCEPTED
```

If symbols are not in watchlist or OpenD returns zero bars, the probe prints `valid empty` instead of failing.

## Diagnostic force-fail verification

To verify that `StartupFeedStatus::Failed` is observable through IPC:

```bash
pkill moo-daemon 2>/dev/null || true
sleep 1
rm -f /tmp/moo.sock
MOO_STARTUP_FEED_FORCE_FAIL=1 cargo run --bin moo-daemon
```

In another terminal:

```bash
cargo run --example phase163_operational_acceptance_probe
```

Expected status output:

```
diagnostics.startup_feed_force_fail = true
startup_feed = Failed
  kind                    = DiagnosticForceFail
  message                 = diagnostic force fail (MOO_STARTUP_FEED_FORCE_FAIL)
  previous_result_present = true
  failed_at_unix_ms       = Some(1782514746378)
```

`previous_result_present` will be `true` if acquisition ran before overwrite.

## Interpreting `StartupFeedStatus`

| Status | Meaning |
|---|---|
| `NotRun` | Acquisition has not executed yet (should not appear after daemon is fully started). |
| `Success(...)` | Acquisition completed. Every candidate received a final decision. Open symbols were subscribed; Closed/Unknown were skipped. |
| `Failed(...)` | Acquisition failed before producing a complete decision set. Check `kind` and `message`. |

### `kind` field in `Failed`

- `RuntimeError` — real error from OpenD or daemon service.
- `DiagnosticForceFail` — diagnostic override (`MOO_STARTUP_FEED_FORCE_FAIL`). Not a real error.

## Interpreting `SkipAutoSubscribe`

`SkipAutoSubscribe` means the daemon did not create a live feed at startup for this symbol. This is expected for symbols whose market state is `Closed` or `Unknown`.

It does **not**:
- Remove the symbol from watchlist
- Block manual IPC `SubscribeEvents` or `EnsureSymbolFeeds`
- Block historical K-line access through `GetCandlesView`

## Operational health checklist

Before calling the daemon healthy, verify:

1. Daemon starts without errors (check logs).
2. `GetStatus` IPC responds.
3. `startup_feed` is `Success` (or `Failed` with known diagnostic reason).
4. `GetCandlesView` returns bars for expected symbols without prior `EnsureSymbolFeeds`.
5. Diagnostic force-fail produces `Failed` status with `kind=DiagnosticForceFail`.
6. No GUI dependencies in `cargo tree`.
7. No polling loops or retry loops active.
