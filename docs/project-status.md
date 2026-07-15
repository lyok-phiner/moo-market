# Project status

## Complete milestone: Industry Detail page

The Industry Detail milestone is complete through Phase 422X at commit:

```text
eb47ab86163c7529d2b25a47a16d638961715c2b
```

Delivery sequence:

| Phase | Completed scope |
|---|---|
| 416 | Daemon API and typed IPC for Industry Detail |
| 417 | Dashboard Industry selection and canonical-code identity |
| 418 / 418B | Detail navigation and asynchronous page state |
| 419 / 419B | Summary presentation and Top20 gainers/losers |
| 420 | Constituent-table interaction |
| 421 | Refresh, daemon cache, stale last-good recovery |
| 422X | Reopen reliability, key-decoding audit, and final single-session live-race acceptance |

The release label for this milestone is **industry-detail-v1**. No Git tag is created as part of this consolidation phase; the repository currently has no documented policy authorizing feature-milestone tags.

## User workflow

1. On Dashboard, use `Tab` to focus Industry and `Up`/`Down` to select a canonical Industry row.
2. Press `Enter` to open Industry Detail.
3. The page displays the full authoritative Industry name, signed change, breadth counts, Top20 Gainers, Top20 Losers, and the constituent table.
4. Use `Tab` to switch between Top Movers and Constituents.
5. In Constituents, use `Up`/`Down` and `PageUp`/`PageDown` to navigate.
6. Press `d` for a forced manual refresh. The page also refreshes automatically every seven seconds.
7. If refresh fails while last-good data is usable, the page retains it with a `STALE` indication and recovers after OpenD succeeds again.
8. Press `Esc` or `q` to return to Dashboard with Industry focus and canonical selection restored. Enter can immediately reopen the same row.

## Runtime and configuration

- A reachable MooMoo/Futu OpenD is required by `moo-daemon`; the TUI never connects to OpenD directly.
- TUI/daemon communication uses the Unix socket selected by `MOO_IPC_SOCKET_PATH` (default documented in `docs/tui-local-run.md`).
- Daemon cache policy is defined by constants in `src/daemon/industry_detail_cache.rs`:
  - `INDUSTRY_DETAIL_CACHE_TTL`: seven seconds.
  - `INDUSTRY_DETAIL_STALE_TTL`: one hour beyond fresh expiry.
  - `INDUSTRY_DETAIL_CACHE_MAX_ENTRIES`: 32.
- Automatic TUI refresh is defined by `INDUSTRY_DETAIL_REFRESH_INTERVAL` in `src/tui/app_detail.rs`: seven seconds.
- Manual refresh key: `d`.

For startup and local runtime instructions, see `docs/tui-local-run.md`. For the data path and request budget, see `docs/industry-detail-architecture.md`.

## Next roadmap

The next roadmap must choose exactly one of: Stock Detail, chart/K-line infrastructure, alert/condition engine, order and position monitoring, or Watchlist analytics expansion. It is intentionally not selected by this milestone-closing phase.
