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
