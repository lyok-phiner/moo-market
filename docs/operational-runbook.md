# moo Operational Runbook

## Quick Reference

| Item | Value |
|---|---|
| Binary | `moo-tui` (terminal), `moo-daemon` (server) |
| Default IPC socket | `/tmp/moo.sock` |
| Default OpenD | `127.0.0.1:11111` |
| Launch script | `./scripts/run-tui.sh` |
| Diagnostic script | `./scripts/diagnose-runtime.sh` |
| Acceptance script | `./scripts/production-acceptance.sh` |
| Health/support/backup tool | `./scripts/operational-readiness.sh` |

## Architecture Overview

```
┌─────────┐   Push    ┌───────────┐   IPC    ┌──────────┐
│  OpenD   │ ────────► │ moo-daemon │ ───────► │ moo-tui  │
│  Server  │ BasicQot  │  cache +   │ events  │  render  │
└─────────┘            │  fanout    │         └──────────┘
                       └───────────┘
```

- **Live-First architecture**: TUI receives live quote updates via daemon IPC events (`SymbolViewUpdated`).
- **No Snapshot bootstrap**: Interactive TUI loads membership via `GetWatchlistView` and obtains quote values exclusively via daemon IPC push events.
- **No direct OpenD access from TUI**: All market data goes through the daemon.
- **Read-only TUI**: No trading, no watchlist modification, no daemon state mutation.

## Startup

### Standard launch

```bash
./scripts/run-tui.sh
```

This script:
1. Validates repository, tools, OpenD reachability
2. Builds daemon and TUI binaries (or uses `--skip-build`)
3. Starts daemon with safe defaults
4. Launches interactive TUI
5. Cleans up daemon on exit

### Manual launch

```bash
# Terminal 1: daemon
MOO_IPC_SOCKET_PATH=/tmp/moo.sock \
MOO_SUBSCRIPTION_STATE_PATH=/tmp/moo-subscriptions.json \
MOO_LOG_LEVEL=info \
target/debug/moo-daemon

# Terminal 2: TUI
target/debug/moo-tui --socket /tmp/moo.sock
```

### Non-interactive modes

```bash
# Snapshot probe (compatibility)
moo-tui --socket /tmp/moo.sock

# Live-first probe
moo-tui --socket /tmp/moo.sock --live-probe

# Live-first soak test (60 seconds)
moo-tui --socket /tmp/moo.sock --live-soak-seconds 60
```

## Diagnostics

### Runtime diagnostics

```bash
./scripts/diagnose-runtime.sh
./scripts/diagnose-runtime.sh --strict
```

Checks: repository status, toolchain, OpenD, binaries, IPC socket, daemon PID, log tail.

### Health snapshot and support bundle

```bash
./scripts/operational-readiness.sh snapshot --output /tmp/moo-health.json
./scripts/operational-readiness.sh support-bundle --output /tmp/moo-support
```

The snapshot records binary identities plus safe runtime file metadata and the health interpretation model. The support bundle adds only a bounded/redacted daemon log tail and checksums. It deliberately excludes config, subscription state, preferences, raw payloads, and environment dumps.

### Backup and restore verification

Stop the TUI and daemon before creating a consistency backup:

```bash
./scripts/operational-readiness.sh backup-create \
  --config /path/to/moo.toml \
  --state /path/to/subscriptions.json \
  --preferences /path/to/tui_preferences.json \
  --output /secure/path/moo-backup
./scripts/operational-readiness.sh backup-verify --backup /secure/path/moo-backup
```

Restore only to an explicit destination while the owning service is stopped:

```bash
./scripts/operational-readiness.sh backup-restore \
  --backup /secure/path/moo-backup \
  --item subscription-state \
  --destination /path/to/restored-subscriptions.json
```

Existing destinations are refused unless `--force` is explicit after preserving current evidence. See `docs/operational_readiness_governance.md` for maintenance, incident, retention, and rollback procedures.

### Interactive layout

The default `moo-tui` main screen is intentionally compact:

```text
Watchlist
```

The Header panel is removed from the default main screen. Current group remains visible in the Watchlist title. Add Symbol input and group picker appear only while those modes are active. Diagnostics are hidden by default and consume no layout height until toggled on. The Watchlist defaults to a high-density scanner (`Symbol`, right-aligned `Last`, right-aligned signed `Change%`); positive percentages include `+`, negative percentages include `-`, symbols are bold, and selected rows preserve green/red/neutral price colors. A short-lived visual-only Last-price accent indicates recent upticks/downticks and expires automatically. Wide terminals also show `US 5m Gainers Top 50` beside the Watchlist, sourced from official `Qot_GetPeriodChangeRank` protocol `3416` every 5 seconds. The title shows last-success time/stale state, rows show response-to-response movement (`NEW`, `↑N`, `↓N`, `-`), and `W` marks active-Watchlist members. Rank symbols are discovery-only and are not auto-subscribed or persisted; `a` explicitly adds the selected symbol and reports success, duplicate membership, or failure.

### TUI inline diagnostics

Press `s` in interactive TUI to toggle the diagnostics panel on demand. Press `s` again to hide it and return the reclaimed space to the Watchlist. Diagnostics calculations continue while hidden. Shows:

| Field | Description |
|---|---|
| `live_health` | Session health: healthy / reconnecting / stalled / recovering |
| `live_events` | Total live symbol events received |
| `live_reconnects` | IPC reconnect count |
| `live_non_monotonic` | Out-of-order quote update-time detections |
| `live_last_age_ms` | Milliseconds since last live event |
| `live_max_gap_ms` | Maximum inter-event gap observed |
| `LIVE_STALLED` | Appears when event stream is stalled (no events >5s) |
| `lat_min/avg/max` | Per-event latency in ms (OpenD→TUI) |
| `live_recovery_attempts` | Automatic recovery restarts |
| `INTEGRITY_ALARM` | Duplicate/gap integrity alarm, if active |

### Production acceptance

```bash
./scripts/production-acceptance.sh
```

Validates: binaries, OpenD, daemon startup, probes (snapshot + live + soak), daemon log cleanup, architecture compliance.

## Health States

The TUI tracks a four-state health machine:

| State | Meaning | Action |
|---|---|---|
| Healthy | Events flowing normally | None |
| Reconnecting | Transport failure, worker retrying | Wait for reconnect |
| Stalled | Connected but no events for >5s | Monitor; auto-recovery at 30s |
| Recovering | Auto-restart attempted after prolonged stall | Wait for events |

## Recovery Procedures

### IPC disconnect

- TUI automatically reconnects every ~250ms
- Each reconnect re-subscribes and re-ensures BasicQuote leases
- Health state shows "reconnecting" during recovery
- No manual intervention needed

### Silent stall (>30s without events)

- TUI automatically restarts live IPC session
- Health state transitions: Stalled → Recovering → Healthy
- No Snapshot fallback
- If recovery fails, manual reload (`r` key) may be needed

### Full daemon restart

```bash
# Kill daemon
kill $(cat /tmp/moo-dev-daemon.pid)

# Restart via launch script
./scripts/run-tui.sh --skip-build
```

### OpenD unavailable

- Daemon reports startup_feed=failed in diagnostics
- TUI shows empty symbol list or "connected" with 0 subscriptions
- No crash; wait for OpenD to become available and reload (`r` key) or restart daemon

## Monitoring

### Key metrics

| Metric | Normal Range | Alert If |
|---|---|---|
| `live_last_age_ms` | <2000ms during market hours | >10000ms during market hours |
| `live_reconnects` | 0 | Increasing rapidly |
| `live_non_monotonic` | 0 | >0 (indicates event ordering issue) |
| `stall_count` | 0 | >0 during known-active market session |
| `latency_ms` | <500ms | >2000ms consistently |

### Log locations

| Log | Path |
|---|---|
| Daemon log | `/tmp/moo-dev-daemon.log` |
| Daemon PID | `/tmp/moo-dev-daemon.pid` |
| IPC socket | `/tmp/moo-dev.sock` |
| Subscription state | `/tmp/moo-dev-subscriptions.json` |

## Known Limitations

1. **No market session awareness in TUI**: Stall detection cannot differentiate market closure from real stalls. Check market hours externally.
2. **Single daemon**: Only one daemon instance per socket path. Multiple TUI instances can share one daemon.
3. **No persistent quota view**: Kline candles require explicit detail refresh (`d` key per symbol).
4. **Hermetic-only latency**: Latency estimates use `Instant` math; no NTP-calibrated timestamps.

## Troubleshooting

### "IPC socket path does not exist"

Daemon is not running. Check:
```bash
./scripts/diagnose-runtime.sh --strict
```

### "OpenD unreachable"

OpenD server is down or wrong host/port:
```bash
MOO_OPEND_PORT=11111 ./scripts/run-tui.sh
```

### "live events = 0" in diagnostics

- Market may be closed
- Daemon may have no active subscriptions
- Check `subscription_count` in diagnostics
- Try manual reload (`r` key in TUI)

### "dirty working tree" warning

Uncommitted changes exist. This is normal during development but should be clean for production acceptance.
```bash
git status
```

### High latency or frequent stalls

- Check OpenD network quality
- Check daemon log for rate limiting (`rate limit`, `too many requests`)
- Reduce watchlist size if symbols > 200
- Restart daemon to clear subscription state
