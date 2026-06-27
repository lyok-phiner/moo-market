# TUI Acceptance Checklist

This document lists available acceptance verification helpers for `moo-tui`.

## Quick Start

```bash
# Build everything
cd code && cargo build --bin moo-daemon --bin moo-tui

# Run all deterministic tests
cd code && cargo test tui:: --lib && cargo test --test tui_architecture_tests
```

## Acceptance Helper Scripts

The following scripts are located under `scripts/` at the project root. Each performs offline daemon verification, optional live socket verification if available, and deterministic test verification.

| Script | Phase | Focus |
|---|---|---|
| `scripts/phase187_tui_runtime_acceptance.sh` | 187 | Runtime interactions (q/r/s/↑/↓), offline daemon error, selection bounds |
| `scripts/phase190_tui_quote_display_acceptance.sh` | 190 | Quote display (Last/Change/Change%), backend-provided fields |
| `scripts/phase191_tui_selected_symbol_detail_acceptance.sh` | 191 | Selected-symbol detail panel |
| `scripts/phase192_tui_watchlist_group_selector_acceptance.sh` | 192 | Manual group input (**historical**, superseded by Phase 195 group picker; kept for reference only) |
| `scripts/phase196_tui_group_picker_acceptance.sh` | 196 | Group picker (g, All + daemon groups, Enter apply, Esc cancel) |
| `scripts/phase198_tui_help_overlay_acceptance.sh` | 198 | Help overlay (h/? open/close, controls, IPC list, safety boundary) |
| `scripts/phase202_tui_launch_options_acceptance.sh` | 202 | Launch options (--help, --socket, --group, --all, invalid combos) |
| `scripts/phase204_tui_symbol_filter_acceptance.sh` | 204 | Symbol quick filter (/, typing, Enter, Esc, c) |
| `scripts/phase206_tui_preferences_acceptance.sh` | 206 | UI preferences persistence (load/save, --help, CLI overrides) |
| `scripts/phase207_tui_layout_status_bar_acceptance.sh` | 207 | Layout cleanup, help-only command guide, bottom status bar, empty-data diagnostics |
| `scripts/phase208_closed_market_previous_day_fallback_acceptance.sh` | 208 | Closed-market previous trading day fallback display and read-only guards |
| `scripts/phase209_previous_trading_day_fallback_date_acceptance.sh` | 209 | Previous trading day fallback date correctness, visibility, and read-only guards |
| `scripts/phase210_market_snapshot_latest_quote_acceptance.sh` | 210 | Market snapshot latest quote source, `Snapshot` label, `quote_time`, and read-only guards |

## Running All Scripts

```bash
# Active helpers (current behavior)
for script in scripts/phase187_tui_runtime_acceptance.sh \
              scripts/phase190_tui_quote_display_acceptance.sh \
              scripts/phase191_tui_selected_symbol_detail_acceptance.sh \
              scripts/phase196_tui_group_picker_acceptance.sh \
              scripts/phase198_tui_help_overlay_acceptance.sh \
              scripts/phase202_tui_launch_options_acceptance.sh \
              scripts/phase204_tui_symbol_filter_acceptance.sh \
              scripts/phase206_tui_preferences_acceptance.sh \
              scripts/phase207_tui_layout_status_bar_acceptance.sh \
              scripts/phase208_closed_market_previous_day_fallback_acceptance.sh \
              scripts/phase209_previous_trading_day_fallback_date_acceptance.sh \
              scripts/phase210_market_snapshot_latest_quote_acceptance.sh; do
  bash "$script"
  echo "---"
done

# Historical helper (Phase 192 manual group input, superseded)
# scripts/phase192_tui_watchlist_group_selector_acceptance.sh
```

## Interactive Checklist (Live Daemon Required)

If a real OpenD-backed daemon socket is available, perform these steps manually:

1. Start daemon: `cargo run --bin moo-daemon`
2. Start TUI: `cargo run --bin moo-tui`
3. Verify table loads with watchlist symbols.
4. Press `g` → verify picker opens, shows `All` + daemon groups with counts.
5. Press `↑`/`↓` → verify picker navigation.
6. Press `Enter` → verify group applies, table reloads.
7. Press `g` then `Esc` → verify picker closes without changing group.
8. Press `h` or `?` → verify help overlay opens with controls, IPC names, safety boundary.
9. Press `Esc` → verify help closes.
10. Press `s` → verify expanded diagnostics toggles; it is not shown by default.
11. Press `r` → verify group reload.
12. Press `q` → verify clean exit.
13. Verify the header is concise and contains no command prompt list.
14. Verify the bottom status bar shows socket, group, `subs`, `clients`, startup, refresh, rows, and data state.
15. Verify empty quote/candle rows use concise table labels while raw errors remain visible in the selected-symbol detail panel.
16. During non-market hours, verify symbols with available history show previous completed trading day data instead of empty quote when live snapshot is empty.
17. Verify fallback source appears as `PrevDay` / previous trading day history and raw `fallback_reason` remains available in selected-symbol detail.
18. Verify the exact selected fallback date/time is visible to the operator as `PrevDay <date/time>` and/or `fallback_time=<date/time>` in selected-symbol detail.
19. Verify the selected fallback date/time matches the expected previous completed trading day for the current session, and raw diagnostics include `selected_bar=<date/time>`.
20. During market or non-market hours, verify symbols with unavailable BasicQuote but usable market snapshot show source `Snapshot`.
21. Verify snapshot update time is visible as `quote_time=<update_time>` or the selected-symbol detail updated-at value.
22. Verify closed-market empty BasicQuote does not immediately fall to `PrevDay <date>` history fallback when a usable market snapshot exists.
23. If market snapshot is unavailable/unusable, verify `PrevDay <date>` history fallback still works when historical daily bars are available.
24. Confirm no automatic `RefreshWatchlist` / `EnsureSymbolFeeds` / `SubscribeEvents` occurred.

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
