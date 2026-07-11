# Local TUI developer launch and diagnostics

Use the Phase 280 developer launcher to validate the local environment, start a script-owned daemon if needed, wait for IPC readiness, and launch the TUI:

```bash
./scripts/run-tui.sh
```

From the project root, the convenience wrapper delegates to the committed script under `code/scripts/run-tui.sh`.

## Interactive live-first behavior

Interactive `moo-tui` is live-first. It loads watchlist membership first, displays rows as `Pending`, then starts a persistent daemon IPC live session using `SubscribeEvents` plus daemon-owned `EnsureSymbolFeeds(BasicQuote)` leases for visible rows. Quote values are populated only by `InitialSymbolView` / `SymbolViewUpdated` messages from the daemon event path.

Interactive mode does not use `GetSnapshot` or snapshot-backed `GetWatchlistMarketDataView` for quote bootstrap. Reload with `r` rebuilds membership, resets rows to `Pending`, restarts the live IPC session, and re-ensures BasicQuote leases without a Snapshot fallback.

Non-interactive probe mode remains a separate compatibility path for connection/status checks and may use one-shot watchlist market-data IPC.

Main quote values are separate from secondary feeds. The main table uses live BasicQuote events; `d` still performs on-demand read-only OrderBook/Ticker/Timeline detail requests for the selected symbol.

## Compact default layout

The default interactive screen is compact and includes:

```text
Core Symbols
Watchlist + US 5m Top50 rank
Selected Symbol Detail
```

The former Header panel is not part of the default main screen. The Watchlist title already carries the current group, while active filter entry and group picking appear only as transient panels when those modes are open. The default Watchlist is a high-density scanner with only `Symbol`, right-aligned `Last`, and right-aligned signed `Change%`; positive percentages show a `+` prefix, negative percentages keep `-`, and unchanged values render consistently as `0.00%`. Symbol cells are bold as the primary visual anchor. Positive values are green, negative values are red, and neutral/pending values are gray. Selected rows keep a distinct background while preserving price direction colors. A short-lived local Last-price flash/accent indicates recent upticks or downticks; it is visual-only, bounded, and does not change market-data semantics. Full quote, OHLC, activity, live status, candles, secondary feeds, and errors remain grouped in Selected Symbol Detail and optional diagnostics.

Diagnostics are hidden by default and reserve no layout height until explicitly toggled with `s`. Health, stall, reconnect, and market-data integrity calculations continue internally while the panel is hidden. Actionable transient states such as reload errors, reconnecting/stalled health, and integrity alarms may still appear as a one-line status message.

The request-driven `US 5m Top50 · Price >= $10` panel beside the Watchlist uses official `Qot_GetPeriodChangeRank` protocol `3416`, fixed to US / 5 minutes / descending / count 50 / offset 0. OpenD applies exactly one server-side Price indicator whose interval has an inclusive USD 10.00 lower boundary and no upper boundary; there is no client-side price filter, overfetch/refill, Snapshot, or BasicQuote filtering request. `Showing: 50 / <all_count>` uses the official filtered response count. The minimum addresses misleading percentage spikes caused by tiny moves in very low-priced stocks; it is not a complete quality, liquidity, or tradability screen. The panel refreshes every 5 seconds and reports `Updated: HH:MM:SS`. Movement shows previous and current positions with delta, for example `5 → 2 ↑3`; only the previous successful filtered response is retained. Rank selection follows the full market-qualified Security across reorder, clamps deterministically if it disappears, and clears for a successful empty response. Refresh is single-flight, so an overlapping tick cannot issue a second request or regress accepted state. Transient failure preserves rows, count, timestamp, movement baseline, and selection. `W` means active-Watchlist membership, `LIVE` means that Watchlist row has received Live-First quote data, and `▶` means the symbol is the current Watchlist detail selection. Rank-only symbols remain unsubscribed. Use `w` to focus Watchlist, `m` to focus rank, and `a` to explicitly add the currently resolved selected rank symbol to the active custom group. Add success, duplicate, invalid-selection, and failure feedback is shown clearly; successful reload updates membership immediately and starts the normal Watchlist Live-First flow. Watchlist detail remains Watchlist-owned.

Small terminals use the same adaptive layout: Watchlist receives the flexible area and Selected Symbol Detail retains a compact fixed area; very small screens degrade by clipping content rather than panicking.

## Configuration and startup

The default configuration path is `config/moo.toml`; select another file with `MOO_CONFIG_PATH`. Resolution precedence is built-in defaults, then TOML, then environment overrides. Copy the checked example before local use:

```bash
cp config/moo.example.toml /tmp/moo.toml
MOO_CONFIG_PATH=/tmp/moo.toml cargo run --bin moo-daemon
cargo run --bin moo-tui -- --socket /tmp/moo.sock
```

Daemon configuration changes require daemon restart. The configured TUI startup theme comes from `[tui].theme` (`high_contrast`, `classic`, or `colorblind_safe`) and can be overridden with `MOO_TUI_THEME`. Press `t` to cycle the active theme immediately for the current session; this does not rewrite config, and restart returns to the configured startup theme. Phase completion and milestone reports are stored in the project-root `reports/` directory, not `code/reports/`.

## Configurable core symbols

The daemon configuration field `core_symbols` can be overridden with `MOO_CORE_SYMBOLS`. Its centralized default is:

```text
US.SPY,US.QQQ,US.IWM,US.IWB
```

These are exchange-traded funds tracking broad US benchmarks. They receive always-on BasicQuote feeds through the existing Live-First lease path independently of active Watchlist membership. If a core symbol is also in Watchlist, owner aggregation creates one effective upstream feed; removing an IPC/Watchlist owner does not remove the core owner. Core membership does not fabricate `W`, `LIVE`, or `▶`, does not own Selected Symbol Detail, and is not coupled to rank.

Values must be canonical market-qualified symbols; bare values such as `SPY`, invalid markets, malformed codes, and empty comma-separated items fail daemon startup. Whitespace is trimmed and duplicate full Security identities are deduplicated in deterministic input order. Set an explicitly empty value to disable core symbols:

```bash
MOO_CORE_SYMBOLS= ./target/debug/moo-daemon
```

Changing the value requires daemon restart. Configuration is the authority; core membership is not written as a runtime modification or fake Watchlist membership. The path has no Snapshot fallback.

## Runtime validation commands

With OpenD running locally:

```bash
cargo run --bin moo-daemon
cargo run --bin moo-tui
cargo run --bin moo-tui -- --live-probe
cargo run --example phase003_live
```

Examples are diagnostics only and are not production dependencies.

## Non-goals

The TUI does not connect directly to OpenD, trade, calculate official quote/rank values locally, poll core quotes, or use Snapshot as a Live-First fallback.

## Runtime diagnostics

Use the Phase 281 diagnostics helper to inspect local runtime health without starting or stopping services:

```bash
./scripts/diagnose-runtime.sh
```

It reports repository status, required tools, relevant environment variables, OpenD TCP reachability, binary presence, IPC socket state, optional read-only TUI probe status, daemon PID-file hints, and daemon log tail output.

By default diagnostics complete even when issues are found and summarize issue/warning counts. Use strict mode when automation should fail on any issue or warning:

```bash
./scripts/diagnose-runtime.sh --strict
```

The diagnostics command is read-only: it does not build binaries, start daemons, stop daemons, remove sockets, remove PID files, or modify logs.

## Prerequisites

- `bash`
- `cargo`
- `rustc`
- `timeout`
- `kill`, `sleep`, and standard shell builtins
- A separately started MooMoo/Futu OpenD instance reachable over TCP

The script only checks TCP reachability. It does not validate OpenD authentication, market permissions, or account state.

## Defaults

The script respects explicit environment values. If values are not set, it uses isolated developer defaults:

```text
MOO_OPEND_HOST=127.0.0.1
MOO_OPEND_PORT=11111
MOO_IPC_SOCKET_PATH=/tmp/moo-dev.sock
MOO_SUBSCRIPTION_STATE_PATH=/tmp/moo-dev-subscriptions.json
MOO_DEV_DAEMON_LOG=/tmp/moo-dev-daemon.log
MOO_DEV_DAEMON_PID_FILE=/tmp/moo-dev-daemon.pid
MOO_LOG_LEVEL=info
```

Also respected when set:

```text
MOO_CONNECT_TIMEOUT_MS
MOO_REQUEST_TIMEOUT_MS
RUST_LOG
```

## Build behavior

By default the script runs:

```bash
cargo build --bin moo-daemon --bin moo-tui
```

Skip build only when existing debug binaries are already present:

```bash
MOO_DEV_SKIP_BUILD=1 ./scripts/run-tui.sh
# or
./scripts/run-tui.sh --skip-build
```

Skip-build mode fails if either binary is missing or not executable.

## Clean git strict mode

A dirty `code/` working tree prints a warning but does not block launch by default.

To require a clean tree:

```bash
MOO_DEV_REQUIRE_CLEAN_GIT=1 ./scripts/run-tui.sh
# or
./scripts/run-tui.sh --require-clean
```

## Existing daemon reuse

If a Unix socket already exists at `MOO_IPC_SOCKET_PATH`, the script runs a read-only TUI status/list load probe. If the daemon is ready, the script prints `reusing existing daemon`, launches the TUI, and does not stop that daemon during cleanup.

If the socket is stale, the script removes only that Unix socket. If the path is a regular file, directory, symlink, or other non-socket object, the script fails and never deletes it.

## Script-owned daemon cleanup

When the script starts `moo-daemon`, it records that PID in `MOO_DEV_DAEMON_PID_FILE`. On normal exit, error, `SIGINT`, or `SIGTERM`, the script sends `SIGTERM` only to that script-owned PID, removes only its matching PID file, and removes only a remaining Unix socket at the configured IPC path.

The daemon log is retained by default for diagnostics.

To keep a script-started daemon running after TUI exit:

```bash
MOO_DEV_KEEP_DAEMON=1 ./scripts/run-tui.sh
# or
./scripts/run-tui.sh --keep-daemon
```

## TUI controls reminder

The script prints a short reminder before launch:

```text
q quit | s diagnostics | t cycle theme | d refresh detail feeds | Tab toggle logical watchlist focus | h/? help
```

## Troubleshooting OpenD connectivity

If OpenD is unavailable, the script fails before daemon startup and prints the checked host/port. Start OpenD separately or set:

```bash
export MOO_OPEND_HOST=127.0.0.1
export MOO_OPEND_PORT=11111
```

## Troubleshooting socket conflicts

If the configured socket path contains a non-socket file, the script refuses to delete it. Choose another socket path or remove the conflicting file manually after verifying it is safe:

```bash
MOO_IPC_SOCKET_PATH=/tmp/moo-dev-alt.sock ./scripts/run-tui.sh
```
