# TUI Read-Only Client Baseline

## Architecture Boundary

```
moo-daemon  <-- IPC -->  moo-tui
```

`moo-tui` is a standalone terminal client process. It communicates with `moo-daemon` over Unix domain socket IPC only.

`moo-tui` must not:
- connect to OpenD directly
- call OpenD protocol methods
- import or access daemon runtime internals for business logic
- mutate subscriptions automatically

## Accepted IPC Calls

`moo-tui` uses only the following read-only requests defined in `src/tui/ipc.rs`:

| Request | Response | Purpose |
|---|---|---|
| `GetStatus` | `Status { status: DaemonStatus }` | Daemon operational status |
| `GetWatchlistGroups` | `WatchlistGroupsResult { view: WatchlistGroupsView }` | Watchlist group names + symbol counts |
| `GetWatchlistMarketDataView { group_name, periods }` | `WatchlistMarketDataViewResult { view: WatchlistMarketDataView }` | Per-symbol watchlist market data |

No other IPC requests are used or allowed.

## Accepted Key Map

| Key | Mode | Action |
|---|---|---|
| `q` | Any | Quit |
| `r` | Normal | Reload current group read-only |
| `s` | Normal | Toggle status panel |
| `g` | Normal | Open group picker |
| `↑` / `↓` | Normal/Picker | Move selection |
| `Enter` | Picker | Apply selected group |
| `Esc` | Picker/Help/Filter | Cancel picker / Close help / Cancel filter input |
| `h` / `?` | Normal/Picker | Open help |
| `h` / `?` / `Esc` | Help | Close help |
| `/` | Normal | Open filter input |
| `c` | Normal | Clear active filter |
| typing | Filter input | Edit filter text |
| `Backspace` | Filter input | Remove last character |
| `Enter` | Filter input | Apply filter |

## Accepted Visible Sections

1. **Header** — concise watch-oriented summary (`moo-tui`, current group, filter, visible rows, data state). It does **not** show socket path or command prompts.
2. **Watchlist table** — `Symbol`, `Last`, `Change`, `Change%`, `Source`, `3m`, `15m`, `1h`, `Errors`.
3. **Selected-symbol detail panel** — full quote/candle detail and raw per-symbol diagnostics.
4. **Bottom status bar** — compact runtime/config diagnostics: connection, socket, group, `subs`, `clients`, startup, refresh, rows, data state.
5. **Expanded diagnostics panel** (optional, toggled by `s`) — detailed diagnostics. It is not shown by default and is not a permanent top block.
6. **Symbol filter** (opened by `/`) — local symbol/name substring filter on loaded rows.
7. **Group picker** (opened by `g`) — `All` + daemon groups with symbol counts.
8. **Help overlay** (opened by `h` / `?`) — controls, read-only IPC list, safety boundary, and status-label explanations.

## Accepted Data Sources

| Section | Data Source |
|---|---|
| Status panel | `DaemonStatus` from `GetStatus` |
| Watchlist table rows | `WatchlistMarketDataView.view.results` |
| Quote display (Last, Change, Change%) | `MarketDataQuoteDisplay` (backend-computed, including daemon-side BasicQuote, market snapshot, or previous trading day fallback when present) |
| Source column | daemon-provided `quote_source` (`BasicQot` / `Snapshot`), legacy `snapshot_source`, or daemon-provided `fallback_source` plus `fallback_time` (`PrevDay <date/time>` display label when available) |
| Candle columns | `CandlesView.items.len()` and status |
| Selected-symbol detail | `MarketDataViewEntry` fields, including `quote_time`, `market_snapshot`, `fallback_time`, and raw `fallback_reason` diagnostics |
| Group picker items | `WatchlistGroupsView.groups` + `symbol_count` |
| `All` alias | TUI client alias for `group_name = None` |

## Safety Boundary

- No direct OpenD access.
- No auto refresh.
- No auto subscribe.
- No trading.
- No polling/retry loop.
- No local market-data calculation (change/change%, indicators, rankings, top movers).
- No group name invention or local group count calculation.
- No GUI/web dependencies (`iced`, `wgpu`, `winit`).

## Offline / Live Runtime Behavior

| Scenario | Behavior |
|---|---|
| Daemon offline (no socket) | TUI shows error: `"cannot connect to daemon at <path>"` |
| Daemon starts after TUI | Reload with `r` |
| Watchlist empty | Shows `"No watchlist symbols available"` |
| Group not found | Shows `"Watchlist group not found: <group>"` |
| Group list unavailable | Picker shows only `All` with error diagnostic |
| All IPC calls succeed | Table, detail, picker, and status all populated |

## Group Selection History

- **Phase 192** introduced a manual group text-input mode via `g`.
- **Phase 194** added `GetWatchlistGroups` as a read-only IPC for group list exposure.
- **Phase 195** replaced manual input with the group picker.
- **Current behavior:** `g` opens the group picker backed by `GetWatchlistGroups`. Group names and counts are daemon-provided. `All` is the TUI alias for `group_name = None`.

Manual group input (Phase 192) is **superseded** and not presented as current behavior.

## Acceptance Helper Scripts

Located in `scripts/` at project root:

- `scripts/phase187_tui_runtime_acceptance.sh` — runtime interactions, offline error, selection bounds
- `scripts/phase190_tui_quote_display_acceptance.sh` — quote display (Last/Change/Change%)
- `scripts/phase191_tui_selected_symbol_detail_acceptance.sh` — selected-symbol detail panel
- `scripts/phase192_tui_watchlist_group_selector_acceptance.sh` (**historical**, superseded by Phase 195 group picker)
- `scripts/phase196_tui_group_picker_acceptance.sh` — group picker (g, All + daemon groups, Enter apply, Esc cancel)
- `scripts/phase198_tui_help_overlay_acceptance.sh` — help overlay (h/? open/close, controls, IPC list, safety boundary)
- `scripts/phase202_tui_launch_options_acceptance.sh` — launch options (--help, --socket, --group, --all)
- `scripts/phase204_tui_symbol_filter_acceptance.sh` — symbol quick filter
- `scripts/phase206_tui_preferences_acceptance.sh` — UI preferences persistence
- `scripts/phase207_tui_layout_status_bar_acceptance.sh` — layout cleanup, bottom status bar, empty-data diagnostics

## Known Live OpenD Caveat

Full live TUI runtime acceptance depends on a real OpenD-backed daemon environment with interactive terminal access.

If OpenD is unavailable, deterministic verification relies on:
- unit tests (53+ TUI tests)
- architecture/source guards (7+ guard tests)
- offline error-path acceptance scripts

## Launch Examples

```bash
# Default: connect to /tmp/moo.sock, start with all symbols
cargo run --bin moo-tui

# Explicit socket path
cargo run --bin moo-tui -- --socket /tmp/moo.sock

# Start with a specific group
cargo run --bin moo-tui -- --group Tech

# Start with all symbols (explicit)
cargo run --bin moo-tui -- --all

# Print usage and exit (no daemon connection)
cargo run --bin moo-tui -- --help
```

Launch options are parsed before any daemon connection. `--help` exits immediately without connecting.

### Socket Precedence

```text
CLI --socket  >  MOO_IPC_SOCKET_PATH env  >  /tmp/moo.sock (default)
```

### Whitespace Group Rule

If `--group` is supplied with a whitespace-only value (e.g. `--group "   "`), it is treated as `--all` (accepting the `group_name = None` semantics).

## Accepted Filter Behavior

1. `/` opens filter input (local client-side buffer, no IPC).
2. Typing edits the filter input buffer.
3. `Backspace` removes a character.
4. `Enter` applies the filter to currently loaded rows.
5. `Esc` cancels filter input and preserves prior filter.
6. `c` in normal mode clears the active filter.
7. Filter is case-insensitive substring match on symbol/code and name display strings.
8. Filter preserves original row order.
9. Filter clamps row selection and selected-symbol detail follows filtered selection.
10. No-match filter shows clean empty filtered state.
11. Filter is preserved across reload (`r`) and group changes.
12. Filter does not emit daemon IPC.
13. Filter does not compute market analytics, rankings, or indicators.

### Key Precedence

```text
1. Help mode (h/?/Esc)
2. Group picker mode (arrows/Enter/Esc)
3. Filter input mode (typing/Enter/Esc/Backspace)
4. Normal mode (all other keys)
```

## Local UI Preferences

`moo-tui` persists operator-convenience UI preferences to a local JSON file.

### Persisted Fields

- `show_status` — status panel visibility
- `last_group` — last active watchlist group (`null` = All)
- `filter_query` — active symbol filter (`null` = no filter)

### NOT Persisted

- socket path (stays CLI/env only)
- loaded market rows, quotes, candles
- selected-symbol details
- group list from daemon
- daemon status or subscriptions
- startup feed decisions
- OpenD data
- account/order/trade data
- raw IPC responses

### File Path

Default: `data/tui_preferences.json`

Env override: `MOO_TUI_PREFS_PATH`

### Precedence

```text
CLI --group/--all  >  persisted last_group  >  hardcoded All
persisted show_status  >  hardcoded false
persisted filter_query  >  no filter
```

### `--help` Behavior

`--help` exits before reading, creating, or writing the preferences file.

### Failure Semantics

| Scenario | Behavior |
|---|---|
| Missing file | Defaults, no warning |
| Malformed JSON | Warning via stderr, defaults |
| Unreadable file | Warning via stderr, defaults |
| Unknown JSON fields | Ignored |
| Version mismatch | Warning via stderr, defaults |
| Write failure | Warning via stderr, no crash |
| Atomic write | Write to `.tmp` then rename |

### Boundary

- Preferences are local UI-only. Never sent over IPC.
- Preferences never trigger daemon mutation.
- Preferences never persist market data.
- Preferences never contain secrets.

## Layout, Status Bar, and Empty Market Data Diagnostics

### Header

The always-visible header is concise and watch-oriented:

```text
moo-tui  group=All  filter=-  rows=2  data=empty
```

The header must not contain:

- socket path
- subscriptions/subscribers
- startup or refresh diagnostics
- command prompt lists such as `q quit r reload s status g groups`

### Command Guide

Keyboard command guidance lives in the `h` / `?` help overlay only. The help overlay contains all accepted keys and the read-only safety boundary.

### Bottom Status Bar

The bottom one-line status bar contains compact runtime diagnostics:

```text
Connected | socket=/tmp/moo.sock | group=All | subs=0 | clients=1 | startup=subscribed 0 | refresh=NotRun | rows=2 | data=empty
```

Label meanings:

- `subs` / `subscriptions`: number of active daemon market-data subscriptions currently held by the daemon subscription table. It is not the number of watchlist symbols.
- `clients` / `subscribers`: number of active IPC/TUI subscriber sessions connected to the daemon. One running TUI normally appears as `clients=1`.
- `startup=subscribed 0`: daemon startup feed decision succeeded, but auto-subscribe subscribed zero symbols. This can be valid under market-state gating/baseline logic.
- `refresh=NotRun`: no runtime `RefreshWatchlist` has been manually executed in this daemon session. TUI must not auto-refresh watchlists.

### Expanded Diagnostics

`s` toggles optional expanded diagnostics. Expanded diagnostics may include socket, group, `subs`, `clients`, startup, refresh, group-list diagnostics, and data/error summary. It is not shown by default.

### Data-State Summary

`data` is a UI-only display summary from already loaded rows/errors:

- `data=ok`: rows have usable quote/candle display and no row errors
- `data=partial`: at least one row has usable data and at least one row/error exists
- `data=empty`: symbols exist but no quote/candle data is usable, or no watchlist symbols exist
- `data=error`: load failed or no rows due to error

This summary does not sort, rank, calculate indicators, or calculate quote change.

### Empty Market Data Diagnostics

Table rows use concise no-data labels such as:

- `No quote`
- `Candles not requested`
- `No market data`
- `Partial`

Raw row errors remain visible in the selected-symbol detail panel and are not hidden or converted into fabricated prices/candles.

### Market Snapshot Latest Quote Display

`GetWatchlistMarketDataView` may return daemon-side latest market snapshot quote data when live/subscribed BasicQuote is unavailable.

TUI behavior:

- displays daemon-provided `MarketDataQuoteDisplay.last/change/change_rate`
- displays `quote_source = MarketSnapshot` as `Snapshot` in the Source column
- displays daemon-provided snapshot update time as `quote_time=<update_time>` in selected-symbol detail and uses it for the detail `updated_at` field
- may display daemon-provided normalized snapshot detail fields such as open/high/low/previous close/volume/turnover
- does not compute snapshot prices, changes, percentages, or timestamps
- does not call any additional IPC beyond `GetWatchlistMarketDataView`
- does not call OpenD, subscribe, refresh, or ensure feeds

Daemon latest quote priority is BasicQuote → Market Snapshot → previous completed trading day history fallback → explicit no-data diagnostics. BasicQuote comes from `Qot_GetBasicQot = 3004`, which requires prior subscription for real-time quote data. Market snapshot comes from `Qot_GetSecuritySnapshot = 3203`. Historical fallback remains `Qot_RequestHistoryKL = 3103`; `Qot_GetKL = 3110` remains prohibited.

## Previous Trading Day Fallback Display

Outside market hours, `GetWatchlistMarketDataView` may return daemon-side previous completed trading day fallback data when BasicQuote/market snapshot/candle data is otherwise empty.

TUI behavior:

- displays daemon-provided `MarketDataQuoteDisplay.last/change/change_rate`
- displays `fallback_source = PreviousTradingDayHistory` as `PrevDay` in the Source column
- when daemon provides `fallback_time`, displays it in the source label as `PrevDay <date/time>` and in selected-symbol detail as `fallback_time=<date/time>`
- displays raw `fallback_reason` diagnostics in selected-symbol detail, including `selected_bar=<date/time>` when provided
- does not compute fallback prices, changes, percentages, candles, or dates
- does not call any additional IPC beyond `GetWatchlistMarketDataView`
- does not call OpenD, subscribe, refresh, or ensure feeds

Daemon fallback uses `Qot_RequestHistoryKL = 3103`. `Qot_GetKL = 3110` remains prohibited for daemon fallback. The daemon selects a deterministic completed daily bar and exposes its exact `fallback_time`; fallback source alone is not considered sufficient visibility.

Date policy limitation: there is no independent exchange holiday calendar in this phase. The daemon relies on OpenD historical daily bars plus weekend/pre-open/post-close gating. If a daily bar date cannot be parsed/validated, daemon returns an explicit `fallback_date_unverified` diagnostic rather than silently presenting it as confirmed previous-trading-day data.

Intraday previous-session fallback is currently explicit-limitation only when unavailable:

```text
closed market: intraday previous-session fallback not implemented
```

Layout cleanup and fallback display are presentation-only on the TUI side: this does not add IPC, does not mutate daemon state, does not subscribe, and does not refresh automatically.

## Future Extension Rules

Any future extension to `moo-tui` must:

1. Preserve the `moo-daemon <-- IPC --> moo-tui` boundary.
2. Not add direct OpenD access.
3. Not add automatic refresh/subscription/polling.
4. Not add local market-data calculation.
5. Not add GUI/web dependencies.
6. Use only accepted IPC unless a new read-only IPC is approved through governance.
7. Be guarded by architecture/source tests.
8. Be documented in this baseline document.
