# Operational Readiness Governance

## Purpose

A releasable Moo build must also be operable: health must be interpretable, failures recover safely, shutdown owns cleanup, diagnostics are supportable without leaking data, backups are verifiable, and incident actions are documented before an outage.

The executable inventory is `docs/operational_readiness_registry.toml`.

## Health model

Health is a set of owned signals, not one process-alive boolean. Operators evaluate:

| Signal | Healthy | Degraded | Critical |
|---|---|---|---|
| Daemon process | expected process and version | stale/missing PID evidence | unexpected exit/startup failure |
| OpenD | `Ready` | `Connecting` or bounded `Backoff` | persistent `Disconnected`/backoff |
| IPC | private Unix socket and probe | startup absence/probe timeout | collision or unusable socket while daemon alive |
| Startup feed | `Success` including safe closed-market skips | bounded `NotRun` or policy fallback | `Failed` |
| Background tasks | owned and running/stopped by lifecycle | lag/reconnect/backpressure | unexpected exit/leak/unbounded shutdown |
| TUI live session | `Healthy` during active market | `Reconnecting`, `Stalled`, `Recovering` | repeated recovery failure with healthy daemon |
| Resources | stable against soak baseline | sustained growth/low disk | exhaustion/write/process failure |

Market closure is not automatically an incident. TUI event age must be interpreted with market state and daemon/OpenD health.

## Daemon health snapshot

The authoritative runtime snapshot is `GetStatus`:

- OpenD state and generation;
- subscriber/subscription/pending counts;
- per-feed lease policy and failure counts;
- startup feed status;
- last refresh status;
- rate-limit state;
- bounded diagnostic identity/config facts.

`GetStatus` is read-only and cannot mutate subscriptions or caches. An unavailable status response is an IPC/daemon health signal, not permission to invent healthy state.

## TUI health

The TUI owns presentation/session health only:

- `Healthy`
- `Reconnecting`
- `Stalled`
- `Recovering`

It also exposes bounded event, reconnect, gap, ordering, latency, and recovery counters. TUI health cannot replace daemon/OpenD status. Recovery must preserve live-first behavior and never add snapshot fallback.

## Background task readiness

Operationally relevant tasks have one owner and shutdown path:

- OpenD supervisor;
- OpenD push routers;
- delayed unsubscribe drain loops;
- IPC server/session writer/event forwarders;
- TUI startup worker;
- TUI live session/recovery worker.

Unexpected termination must be logged and visible through process/session degradation. A new long-running task requires owner, start condition, health evidence, cancellation path, bounded shutdown, and tests.

## Resource health

No fixed universal RSS/FD threshold is claimed. Releases establish baselines through performance and soak tests. Operators alert on:

- sustained RSS, file-descriptor, thread, queue, cache, or diagnostic-file growth;
- low free space on state/log paths;
- repeated write failures;
- increasing lag/backpressure/reconnect counters;
- latency exceeding the documented baseline persistently.

`scripts/operational-readiness.py snapshot` records safe file metadata and the health interpretation model. Platform process metrics may be added when a portable, tested owner exists.

## Failure recovery

### OpenD connection loss

The single daemon supervisor transitions through `Connecting`, `Backoff`, and `Ready`, uses bounded exponential delay/jitter, and bootstraps once per successful generation. Shutdown cancels backoff. Operators verify OpenD availability and let automatic recovery work before restarting.

### IPC disconnect or silent stall

The TUI reconnects, re-subscribes events, and re-establishes visible feed leases. Prolonged stall triggers bounded recovery. If a read-only probe fails while the daemon is expected alive, capture evidence and restart the coordinated pair.

### Corrupted subscription state

Startup must not crash or partially apply malformed state. The corrupt file is quarantined manually after evidence collection; startup proceeds without restored candidates according to current owner behavior. Restore only a checksum-verified JSON backup while the daemon is stopped.

### Corrupted TUI preferences

The TUI reports a warning and uses safe defaults. Quarantine/remove the file or restore a verified version-1 backup while the TUI is stopped.

### Invalid configuration

Validation fails before the OpenD supervisor starts. Fix the identified field or restore the prior config. Do not loop-restart an invalid configuration and do not expose supplied secret values in errors.

### Startup failure

Preserve the startup log, version identity, config path metadata, OpenD endpoint, socket/state metadata, and support snapshot. Distinguish config failure, OpenD connection/backoff, bootstrap failure, diagnostic force-fail, and IPC bind collision.

## Service lifecycle and graceful shutdown

Normal shutdown sequence:

1. receive termination signal;
2. mark OpenD `ShuttingDown`;
3. stop supervisor/backoff;
4. stop push routers;
5. signal and join drain loops with bounded timeout;
6. persist current subscription intent atomically/private;
7. remove only the owned Unix socket;
8. log completion.

The TUI restores terminal state and saves local preferences on normal exit. Diagnostics/readiness tools never start, stop, kill, delete sockets, or modify runtime state.

If graceful shutdown exceeds the operator timeout, send TERM once, preserve evidence, and escalate according to incident severity. Do not repeatedly signal or delete a non-socket path.

## Runtime diagnostics and support bundle

Use:

```bash
scripts/diagnose-runtime.sh
scripts/operational-readiness.sh snapshot --output /tmp/moo-health.json
scripts/operational-readiness.sh support-bundle --output /tmp/moo-support
```

A support bundle contains only:

- health snapshot;
- binary version identities;
- runtime file existence/type/size/mode metadata;
- bounded/redacted daemon log tail when available;
- bundle manifest with checksums.

It excludes config/state/preferences contents, environment dumps, credentials, raw IPC/OpenD payloads, market-data dumps, and unbounded logs. Operators review bundles before sharing.

## Backup and restore

### Create and verify

With daemon and TUI stopped for a consistent copy:

```bash
scripts/operational-readiness.sh backup-create \
  --config /path/to/moo.toml \
  --state /path/to/subscriptions.json \
  --preferences /path/to/tui_preferences.json \
  --output /secure/path/moo-backup
scripts/operational-readiness.sh backup-verify --backup /secure/path/moo-backup
```

The backup tool:

- includes only registered config/state/preferences files that exist;
- validates TOML/JSON before copying;
- applies private file mode;
- records source, size, type, and SHA-256;
- verifies every copied file.

Backup availability is not backup readiness until verification succeeds.

### Restore drill

Restore one item to an explicit destination:

```bash
scripts/operational-readiness.sh backup-restore \
  --backup /secure/path/moo-backup \
  --item subscription-state \
  --destination /path/to/restored-subscriptions.json
```

The destination is never overwritten unless `--force` is explicit after preserving current evidence. Restore validates checksum and syntax through a private temporary file before atomic replacement. Start the matching release and verify config/status/IPC after restoration.

Backups may contain confidential operator data. Store them in access-controlled locations, encrypt them using deployment-owned controls, define retention, and test deletion. Moo does not claim backup encryption/key management.

## Maintenance and upgrade checklist

### Before maintenance

- [ ] Record daemon/TUI version identity and current Git/release package.
- [ ] Capture a health snapshot and current alerts.
- [ ] Verify OpenD endpoint/service status.
- [ ] Stop mutation/interactive activity and plan downtime.
- [ ] Create and verify config/state/preferences backup.
- [ ] Retain prior coordinated release package and checksums.
- [ ] Review release migration and rollback sections.

### Upgrade

- [ ] Stop TUI, then gracefully stop daemon.
- [ ] Confirm owned socket is removed and no process remains.
- [ ] Deploy matching daemon/TUI binaries together.
- [ ] Preserve operator config; run any approved non-destructive migration.
- [ ] Start daemon and verify version, OpenD generation, startup feed, IPC, task diagnostics, and state load.
- [ ] Start TUI and verify membership, live-session health, reconnect counters, and no integrity alarms.
- [ ] Run bounded smoke/acceptance appropriate to market state.

### After maintenance

- [ ] Compare health/resource counters with baseline.
- [ ] Confirm backup remains readable until rollback window closes.
- [ ] Record result, warnings, and rollback readiness.
- [ ] Remove temporary support bundles/backups according to retention policy.

## Incident response

### Severity

- **SEV-1:** data-safety/security event, widespread outage, repeated crash, corrupting writes, or inability to restore.
- **SEV-2:** daemon/OpenD/IPC unavailable with safe data, sustained stale market data during active session, or failed automatic recovery.
- **SEV-3:** degraded diagnostics, intermittent reconnect/latency, isolated TUI issue, or maintenance warning.

### Response lifecycle

1. **Detect:** identify signal, time, market state, release identity, and affected scope.
2. **Stabilize:** stop unsafe writes/restarts; preserve service if read-only degradation is safer.
3. **Collect:** health snapshot, support bundle, release metadata, bounded logs, and backup verification result.
4. **Diagnose:** classify config, process, OpenD, IPC, task, resource, persistence, or release failure.
5. **Recover:** use automatic recovery, coordinated restart, restore, or rollback; never invent data or bypass safety gates.
6. **Verify:** status, version, OpenD, IPC, startup feed, subscriptions, TUI health, resources, and cleanup.
7. **Communicate:** record impact, actions, unresolved risk, and next update.
8. **Review:** root cause, detection gap, tests, runbook/governance change, owner, and due date.

Support evidence must be redacted and access-controlled. Never attach credentials, full config/state, raw private market payloads, or unrestricted dumps to an incident ticket.

## Operational readiness checklist

A release/deployment is operationally ready only when:

- [ ] health signals and thresholds/actions are registered;
- [ ] automatic/manual recovery paths are tested;
- [ ] graceful shutdown and owned cleanup pass;
- [ ] support bundle collection is bounded and safe;
- [ ] config/state/preferences backup verifies;
- [ ] restore drill succeeds to an isolated destination;
- [ ] release/rollback package is retained;
- [ ] maintenance and incident contacts/ownership are assigned by deployment;
- [ ] known limitations and advisory risks are accepted explicitly;
- [ ] full locked regression and release checks pass.

## Prohibited operational practices

Automatic readiness failure:

- health defined only as process existence;
- deleting unknown/non-socket paths to recover IPC;
- repeated blind restarts without evidence or backoff;
- unverified backup or destructive restore;
- support bundles containing config/state/preferences contents or credentials;
- mismatched daemon/TUI versions;
- disabling market-state, IPC, security, or persistence safeguards for recovery;
- claiming active-market health solely from event age during closed market;
- unowned background tasks or shutdown paths;
- incident closure without verification and follow-up owner.

## Required phase report

Every phase touching startup/shutdown, tasks, OpenD, IPC, health/status, diagnostics, logs, persistence, config, files, recovery, deployment, or release behavior must include `Operational Readiness Impact`:

- health signals/states and operator action impact;
- automatic/manual recovery impact;
- startup/shutdown/task cleanup impact;
- diagnostics/support-bundle safety impact;
- backup/restore/schema/verification impact;
- maintenance/upgrade/rollback impact;
- incident response and tests/limitations.
